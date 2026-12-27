use super::chrome::bar::Choice;
use super::{App, Gallery, Request};
use crate::library::{File, Page, PAGE_SIZE};
use gooncave_core::{
    db::Database, delete_checked, empty_trash, restore_file, trash_page, TRASH_DAYS,
};
use makepad_widgets::*;
use std::collections::{HashMap, HashSet};

pub(super) const ROW: f64 = 76.;

#[derive(Debug)]
pub enum Change {
    Delete {
        files: Vec<(String, String)>,
        enabled: bool,
    },
    Restore(String),
    Empty,
}

impl Change {
    fn selected(files: &[File], ids: &HashSet<String>, enabled: bool) -> Option<Self> {
        let files: Vec<_> = files
            .iter()
            .filter(|f| ids.contains(&f.id))
            .map(|f| (f.id.clone(), f.sha256.clone()))
            .collect();
        (!files.is_empty()).then_some(Self::Delete { files, enabled })
    }

    pub(super) fn warning(&self) -> String {
        match self {
            Self::Delete { files, enabled } => {
                let n = files.len();
                let noun = if n == 1 { "file" } else { "files" };
                let retention = if *enabled {
                    format!("Kept in Trash for {TRASH_DAYS} days.")
                } else {
                    "Trash is off. Deletion is permanent.".to_owned()
                };
                format!("Delete {n} {noun} on every device? All identical copies are affected. Synced site favorites may be removed. {retention}")
            }
            Self::Empty => {
                "Empty Trash on every device? All files in Trash will be deleted for good.".into()
            }
            Self::Restore(_) => String::new(),
        }
    }

    pub async fn run(self, db: &Database) -> Result<String, String> {
        match self {
            Self::Restore(sha) => restore_file(db, sha)
                .await
                .map(|_| "Restored to Library".into())
                .map_err(|e| e.to_string()),
            Self::Empty => empty_trash(db)
                .await
                .map(|_| "Trash emptied".into())
                .map_err(|e| e.to_string()),
            Self::Delete { files, enabled } => {
                let total = files.len();
                let mut done = 0;
                let mut first = None;
                // Keep selection order for the first error, but trash each digest once.
                let mut copies = HashMap::new();
                for (_, hash) in &files {
                    *copies.entry(hash).or_insert(0usize) += 1;
                }
                for (id, hash) in &files {
                    let Some(count) = copies.remove(hash) else {
                        continue;
                    };
                    match delete_checked(db, id, Some((hash.clone(), enabled))).await {
                        Ok(true) => {
                            done += count;
                            continue;
                        }
                        Ok(false) => {
                            first.get_or_insert_with(|| "File not found".to_owned());
                        }
                        Err(e) => {
                            first.get_or_insert_with(|| e.to_string());
                        }
                    }
                }
                if let Some(reason) = first {
                    return Err(format!("Deleted {done} of {total}. {reason}"));
                }
                Ok(format!(
                    "Deleted {done} {}",
                    if done == 1 { "item" } else { "items" }
                ))
            }
        }
    }
}

pub async fn page(db: &Database, offset: usize) -> Result<Page, String> {
    let value = trash_page(db, Some(PAGE_SIZE as u32), offset)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_value(value).map_err(|e| e.to_string())
}

#[derive(Default)]
pub(super) struct Trash {
    pub open: bool,
    pub enabled: Option<bool>,
    pub confirm: Option<Change>,
    pub running: bool,
    pub selected: Option<usize>,
    pub result: Option<Result<String, String>>,
    pub(super) refresh: bool,
}

impl Trash {
    pub(super) fn dismiss_requested(&self, event: &Event) -> bool {
        (self.open || self.busy()) && super::dismiss_requested(event)
    }

    pub fn busy(&self) -> bool {
        self.running || self.confirm.is_some()
    }
}

impl Gallery {
    fn switch_trash(&mut self, cx: &mut Cx, open: bool) {
        self.completion.dismiss(cx, true);
        self.selection.ids.clear();
        self.points.clear();
        self.trash.open = open;
        self.trash.refresh = false;
        self.trash.selected = None;
        self.search(cx, self.query.clone());
        cx.set_key_focus(self.area);
    }

    fn change_trash(&mut self, cx: &mut Cx, change: Change) {
        self.trash.running = true;
        self.selection.ids.clear();
        self.request(cx, Request::ChangeTrash(change));
        self.area.redraw(cx);
    }

    pub(super) fn draw_trash_row(&mut self, cx: &mut Cx2d, row: Rect, index: usize) {
        let file = &self.files[index];
        let name = file.path.rsplit(['/', '\\']).next().unwrap_or(&file.path);
        let max = ((row.size.x - ROW - 12.) / 11.).max(1.) as usize;
        let mut text: String = name.chars().take(max).collect();
        if text.len() < name.len() {
            text.push('…');
        }
        let remaining = match file.days_left {
            Some(1) => "1 day left".into(),
            Some(n) if n > 1 => format!("{n} days left"),
            _ => "Expired".into(),
        };
        let pos = row.pos + dvec2(ROW + 8., 10.);
        self.message.draw_abs(cx, pos, &text);
        self.message.draw_abs(cx, pos + dvec2(0., 27.), &remaining);
    }
}

impl App {
    pub(super) fn trash_events(&self, cx: &mut Cx, event: &Event, g: &mut Gallery) -> bool {
        let was_busy = g.trash.busy();
        let was_open = g.trash.open;
        let back = g.trash.dismiss_requested(event);
        if let Some(result) = g.trash.result.take() {
            g.trash.running = false;
            g.notices.push_back(match result {
                Ok(message) => super::imports::Notice::Success(message),
                Err(message) => super::imports::Notice::Error(message),
            });
            g.switch_trash(cx, was_open);
        } else if g.trash.confirm.is_some() {
            if back {
                g.trash.confirm = None;
            } else if let Event::Actions(actions) = event {
                if super::chrome::prompt::PromptAction::Cancel.clicked(actions) {
                    g.trash.confirm = None;
                } else if super::chrome::prompt::PromptAction::Apply.clicked(actions) {
                    if let Some(change) = g.trash.confirm.take() {
                        if g.detail.is_some() {
                            g.stage_viewer_delete(cx, change);
                        } else {
                            g.change_trash(cx, change);
                        }
                    }
                }
            }
        } else if !g.trash.running
            && !g.bulk.running
            && g.detail.is_none()
            && g.bulk.adding.is_none()
        {
            if was_open && back {
                g.switch_trash(cx, false);
            } else if was_open && std::mem::take(&mut g.trash.refresh) {
                g.switch_trash(cx, true);
            } else if let Event::Actions(actions) = event {
                if !was_open && std::mem::take(&mut g.chrome.trash) {
                    g.switch_trash(cx, true);
                } else if was_open && self.ui.button(cx, ids!(trash_nav)).clicked(actions) {
                    g.switch_trash(cx, false);
                } else if was_open {
                    if self.ui.button(cx, ids!(empty_trash)).clicked(actions) && !g.files.is_empty()
                    {
                        g.trash.confirm = Some(Change::Empty);
                    } else if self.ui.button(cx, ids!(restore_file)).clicked(actions) {
                        if let Some(file) = g.trash.selected.and_then(|i| g.files.get(i)) {
                            g.change_trash(cx, Change::Restore(file.sha256.clone()));
                        }
                    } else if self.ui.button(cx, ids!(reload_trash)).clicked(actions) {
                        g.switch_trash(cx, true);
                    }
                } else if Choice::Delete.clicked(actions) {
                    if let Some(enabled) = g.trash.enabled {
                        g.trash.confirm = Change::selected(&g.files, &g.selection.ids, enabled);
                    }
                }
            }
        }
        let busy = g.trash.busy();
        let open = g.trash.open;
        if was_open && !open && std::mem::take(&mut g.settings.from_trash) {
            g.chrome.settings = true;
        }
        if !was_busy && busy {
            g.selection.cancel(cx);
            g.points.clear();
            g.completion.dismiss(cx, true);
            cx.set_key_focus(g.area);
        }
        if g.trash.confirm.is_none() && !g.removing_tag() && !g.explore.selection.confirming() {
            g.dialog = None;
        }
        if was_busy != busy || was_open != open {
            self.ui
                .widget(cx, ids!(trash_bar))
                .set_visible(cx, open && !busy);
            self.ui.widget(cx, ids!(bottom_bar)).set_visible(cx, !busy);
            g.area.redraw(cx);
        }
        self.ui
            .widget(cx, ids!(restore_file))
            .set_visible(cx, open && g.trash.selected.is_some());
        self.ui
            .widget(cx, ids!(empty_trash))
            .set_visible(cx, open && !g.files.is_empty());
        busy || was_busy
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library;

    #[tokio::test]
    async fn emptying_trash_never_deletes_a_new_file_at_the_old_path() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let original = db.library().root.join("picture.png");
        ::image::RgbImage::new(32, 64).save(&original).unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let files = library::page(&db, Default::default(), 0)
            .await
            .unwrap()
            .files;
        let ids = files.iter().map(|f| f.id.clone()).collect();
        Change::selected(&files, &ids, true)
            .unwrap()
            .run(&db)
            .await
            .unwrap();
        ::image::RgbImage::new(64, 32).save(&original).unwrap();
        let replacement = std::fs::read(&original).unwrap();
        let result = Change::Empty.run(&db).await;
        assert!(original.exists(), "The replacement was deleted");
        assert_eq!(std::fs::read(original).unwrap(), replacement);
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn identical_files_share_one_trash_entry_and_restore_together() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let original = db.library().root.join("first.png");
        let copy = db.library().root.join("second.png");
        ::image::RgbImage::new(32, 64).save(&original).unwrap();
        std::fs::copy(&original, &copy).unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let files = library::page(&db, Default::default(), 0)
            .await
            .unwrap()
            .files;
        assert_eq!(files.len(), 2);
        let ids = files.iter().map(|f| f.id.clone()).collect();
        let change = Change::selected(&files, &ids, true).unwrap();
        assert!(change.warning().contains("2 files on every device"));
        let single =
            Change::selected(&files, &HashSet::from([files[0].id.clone()]), false).unwrap();
        assert!(single.warning().contains("1 file on every device"));
        assert!(single.warning().contains("permanent"));
        let first = &files[0];
        assert!(
            delete_checked(&db, &first.id, Some(("different".into(), true)))
                .await
                .is_err()
        );
        assert!(
            delete_checked(&db, &first.id, Some((first.sha256.clone(), false)))
                .await
                .is_err()
        );
        assert_eq!(page(&db, 0).await.unwrap().total, 0);
        assert_eq!(change.run(&db).await.unwrap(), "Deleted 2 items");
        assert!(original.exists() && copy.exists());
        assert_eq!(
            library::page(&db, Default::default(), 0)
                .await
                .unwrap()
                .total,
            0
        );
        let trash = page(&db, 0).await.unwrap();
        assert_eq!(trash.total, 1);
        assert_eq!(trash.files[0].days_left, Some(TRASH_DAYS));
        let restore = || Change::Restore(first.sha256.clone());
        restore().run(&db).await.unwrap();
        assert!(restore().run(&db).await.is_err());
        assert_eq!(
            library::page(&db, Default::default(), 0)
                .await
                .unwrap()
                .total,
            2
        );
        Change::selected(&files, &ids, true)
            .unwrap()
            .run(&db)
            .await
            .unwrap();
        Change::Empty.run(&db).await.unwrap();
        assert!(!original.exists() && !copy.exists());
        assert!(restore().run(&db).await.is_err());
    }
}

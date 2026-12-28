use super::chrome::bar::Choice;
use super::chrome::prompt::{Prompt, PromptAction};
use super::imports::Notice;
use super::viewer_actions::{vote, StarFields};
use super::{App, Gallery, Request};
use gooncave_core::{add_manual_tag, db::Database, suppress_file_tags};
use makepad_widgets::*;
use std::collections::HashMap;

#[derive(Debug)]
pub enum Edit {
    Add(String),
    Remove(String),
    Star,
}

#[derive(Debug)]
pub struct Batch {
    ids: Vec<String>,
    edit: Edit,
}

impl Edit {
    async fn apply(
        &self,
        db: &Database,
        id: &str,
        votes: &mut HashMap<String, StarFields>,
    ) -> Result<(), String> {
        let found = match self {
            Edit::Add(text) => {
                for tag in text.split_whitespace() {
                    if !add_manual_tag(db, id.into(), tag, "general")
                        .await
                        .map_err(|e| e.to_string())?
                    {
                        return Err("File not found".into());
                    }
                }
                true
            }
            Edit::Remove(text) => {
                let tags: Vec<_> = text.split_whitespace().collect();
                suppress_file_tags(db, id.into(), &tags)
                    .await
                    .map_err(|e| e.to_string())?
                    .is_some()
            }
            Edit::Star => {
                let result = vote(db, id.into()).await?;
                votes.insert(id.into(), result.fields);
                if let Some(message) = result.error {
                    return Err(message);
                }
                true
            }
        };
        found.then_some(()).ok_or_else(|| "File not found".into())
    }
}

impl Batch {
    pub async fn run(self, db: &Database) -> (Notice, HashMap<String, StarFields>) {
        let mut votes = HashMap::new();
        let total = self.ids.len();
        let mut failed = Vec::new();
        let mut first = None;
        for id in self.ids {
            if let Err(message) = self.edit.apply(db, &id, &mut votes).await {
                first.get_or_insert(message);
                failed.push(id);
            }
        }
        let verb = match self.edit {
            Edit::Star => "Starred",
            Edit::Add(_) => "Tagged",
            Edit::Remove(_) => "Untagged",
        };
        let message = if let Some(reason) = first {
            format!(
                "{verb} {} of {total}. {} failed: {reason}",
                total - failed.len(),
                failed.len()
            )
        } else {
            format!(
                "{verb} {total} {}",
                if total == 1 { "item" } else { "items" }
            )
        };
        let notice = if failed.is_empty() {
            Notice::Success(message)
        } else {
            Notice::Retry(
                message,
                Batch {
                    ids: failed,
                    edit: self.edit,
                },
            )
        };
        (notice, votes)
    }
}

#[derive(Default)]
pub(super) struct Bulk {
    pub adding: Option<bool>,
    focus_after_draw: bool,
    pub can_submit: bool,
    field: Option<Rect>,
    pub running: bool,
}

impl Gallery {
    pub(super) fn submit_batch(&mut self, cx: &mut Cx, retry: Batch) {
        self.bulk.running = true;
        self.request(cx, Request::Batch(retry));
        self.area.redraw(cx);
    }
    fn apply_edit(&mut self, cx: &mut Cx, edit: Edit) {
        let ids = self
            .files
            .iter()
            .filter(|file| self.selection.ids.contains(&file.id))
            .map(|file| file.id.clone())
            .collect();
        self.selection.cancel(cx);
        self.selection.ids.clear();
        self.submit_batch(cx, Batch { ids, edit });
    }
}

impl App {
    pub(super) fn bulk_events(&self, cx: &mut Cx, event: &Event, g: &mut Gallery) -> bool {
        let input = self.ui.text_input(cx, ids!(edit_tags));
        let editing = g.bulk.adding.is_some();
        let mut cancel = editing && super::dismiss_requested(event);
        if let Event::Actions(actions) = event {
            if let Some(adding) = g.bulk.adding {
                cancel |= PromptAction::Cancel.clicked(actions);
                if !cancel
                    && (input.returned(actions).is_some() || PromptAction::Apply.clicked(actions))
                {
                    let text = input.text();
                    if !text.trim().is_empty() {
                        g.apply_edit(
                            cx,
                            if adding {
                                Edit::Add(text)
                            } else {
                                Edit::Remove(text)
                            },
                        );
                        cancel = true;
                    }
                } else if input.changed(actions).is_some() {
                    g.edit(cx, &input, true);
                }
            } else if !g.bulk.running && !g.selection.ids.is_empty() {
                let adding = Choice::Add.clicked(actions);
                if adding || Choice::Remove.clicked(actions) {
                    g.completion.dismiss(cx, true);
                    g.selection.cancel(cx);
                    g.bulk.adding = Some(adding);
                    super::style_field(cx, input.clone(), g.palette());
                    input.set_text(cx, "");
                    g.bulk.can_submit = false;
                    g.area.redraw(cx);
                } else if g.stars_enabled && Choice::Star.clicked(actions) {
                    g.apply_edit(cx, Edit::Star);
                }
            }
        }
        if cancel {
            g.bulk.adding = None;
            g.completion.dismiss(cx, true);
            cx.set_key_focus(g.area);
            g.area.redraw(cx);
        }
        let open = g.bulk.adding.is_some();
        let field = g
            .bulk
            .adding
            .map(|adding| Prompt::new(g.area.rect(cx), adding).field);
        if field != g.bulk.field {
            g.bulk.field = field;
            if let Some(r) = field {
                self.ui.view(cx, ids!(edit_bar)).set_walk(
                    cx,
                    Walk {
                        abs_pos: Some(r.pos),
                        width: Size::Fixed(r.size.x),
                        height: Size::Fixed(r.size.y),
                        ..Default::default()
                    },
                );
            }
        }
        if open
            && matches!(
                event,
                Event::Actions(_) | Event::KeyDown(_) | Event::MouseUp(_) | Event::TouchUpdate(_)
            )
        {
            let enabled = !input.text().trim().is_empty();
            if enabled != g.bulk.can_submit {
                g.bulk.can_submit = enabled;
                g.area.redraw(cx);
            }
        }
        if open != editing {
            self.ui.widget(cx, ids!(edit_bar)).set_visible(cx, open);

            g.bulk.focus_after_draw = open;
        }
        if g.bulk.focus_after_draw && matches!(event, Event::Draw(_)) {
            g.bulk.focus_after_draw = false;
            input.take_key_focus_from_user(cx);
        }
        editing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::page;

    #[tokio::test]
    async fn mixed_edits_retry_only_failed_files_and_respect_cooldown() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        ::image::RgbImage::new(32, 64)
            .save(db.library().root.join("picture.png"))
            .unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let id = page(&db, Default::default(), 0)
            .await
            .unwrap()
            .files
            .remove(0)
            .id;
        let batch = Batch {
            ids: vec!["missing".into(), id.clone()],
            edit: Edit::Add("circle   blue".into()),
        };
        let (report, votes) = batch.run(&db).await;
        assert!(votes.is_empty());
        assert_eq!(report.duration(), 10.);
        let Notice::Retry(message, batch) = report else {
            panic!("missing retry")
        };
        assert_eq!(message, "Tagged 1 of 2. 1 failed: File not found");
        assert_eq!(batch.ids, ["missing"]);
        let count = || {
            db.call(|c| {
                Ok(c.query_row(
                    "SELECT COUNT(*) FROM file_tags WHERE source='MANUAL'",
                    [],
                    |r| r.get::<_, i64>(0),
                )?)
            })
        };
        assert_eq!(count().await.unwrap(), 2);
        Edit::Remove("circle blue".into())
            .apply(&db, &id, &mut HashMap::new())
            .await
            .unwrap();
        assert_eq!(count().await.unwrap(), 0);
        let (success, votes) = Batch {
            ids: vec![id.clone()],
            edit: Edit::Star,
        }
        .run(&db)
        .await;
        assert_eq!(success.duration(), 4.);
        assert!(matches!(success,Notice::Success(text) if text=="Starred 1 item"));
        let mut file = page(&db, Default::default(), 0)
            .await
            .unwrap()
            .files
            .remove(0);
        let deadline = file.next_star_at.take().unwrap();
        file.stars = None;
        votes[&id].apply(&mut file);
        assert_eq!(file.stars, Some(1));
        assert_eq!(file.next_star_at.as_ref(), Some(&deadline));
        let (retry, refused) = Batch {
            ids: vec![id.clone(), "missing".into()],
            edit: Edit::Star,
        }
        .run(&db)
        .await;
        assert!(matches!(retry, Notice::Retry(text, _) if text.contains("24 hours")));
        assert_eq!(refused.len(), 1);
        file.next_star_at = None;
        refused[&id].apply(&mut file);
        assert_eq!(file.next_star_at, Some(deadline));
    }
}

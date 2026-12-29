use super::*;
use crate::query::Blacklist;
use serde_json::json;

pub(in crate::app) struct Saved {
    pub list: Blacklist,
    undo: Option<Job>,
    added: bool,
    saved: bool,
}

fn parse(value: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    value
        .split(crate::completion::separator)
        .map(core::normalize_tag)
        .filter(|tag| !tag.is_empty() && seen.insert(tag.clone()))
        .collect()
}

#[derive(Clone, Copy, Debug)]
pub(in crate::app) enum Target {
    Explore,
    Subscriptions,
    Library,
}
impl Target {
    pub(super) fn active(self, list: &Blacklist) -> bool {
        match self {
            Self::Explore => list.apply_to_explore,
            Self::Subscriptions => list.apply_to_subscriptions,
            Self::Library => list.apply_to_gallery,
        }
    }
    fn key(self) -> &'static str {
        match self {
            Self::Explore => "applyToExplore",
            Self::Subscriptions => "applyToSubscriptions",
            Self::Library => "applyToGallery",
        }
    }
}

impl Job {
    pub(in crate::app) async fn run_blacklist(
        self,
        db: &core::db::Database,
    ) -> Result<Saved, String> {
        db.call(move |conn| {
            let mut list: Blacklist =
                serde_json::from_value(core::read_settings(conn, "blacklist")?)
                    .map_err(|e| core::Error::Storage(e.to_string()))?;
            let mut undo = None;
            let added = matches!(self, Job::Add(_));
            let saved = matches!(self, Job::Save(_));
            let patch = match self {
                Job::Load => None,
                Job::Target(target) => Some(json!({(target.key()): !target.active(&list)})),
                Job::Add(text) => {
                    for tag in parse(&text) {
                        if !list.tags.contains(&tag) {
                            list.tags.push(tag);
                        }
                    }
                    Some(json!({"tags":list.tags}))
                }
                Job::Save(rows) => Some(json!({"tags":parse(&rows.join(" "))})),
                Job::Remove(tag) => {
                    if let Some(i) = list.tags.iter().position(|v| v == &tag) {
                        list.tags.remove(i);
                        undo = Some(Job::Restore(tag, list.tags[i..].to_vec()));
                    }
                    Some(json!({"tags":list.tags}))
                }
                Job::Restore(tag, next) => {
                    if !list.tags.contains(&tag) {
                        let index = next
                            .into_iter()
                            .find_map(|name| list.tags.iter().position(|v| v == &name))
                            .unwrap_or(list.tags.len());
                        list.tags.insert(index, tag);
                    }
                    Some(json!({"tags":list.tags}))
                }
                _ => return Err(core::Error::Invalid("Unsupported blacklist change.".into())),
            };
            if let Some(patch) = patch {
                list = serde_json::from_value(core::update_settings(conn, "blacklist", patch)?)
                    .map_err(|e| core::Error::Storage(e.to_string()))?;
            }
            Ok(Saved {
                list,
                undo,
                added,
                saved,
            })
        })
        .await
        .map_err(|e| e.to_string())
    }
}
impl State {
    pub(super) fn already_hidden(&self, text: &str) -> bool {
        parse(text)
            .iter()
            .all(|tag| self.blocked.as_ref().is_some_and(|b| b.tags.contains(tag)))
    }
}
impl Gallery {
    pub(in crate::app) fn open_blacklist(&mut self, cx: &mut Cx) {
        self.open_list(cx, true);
    }
    pub(in crate::app) fn blacklist_reply(
        &mut self,
        cx: &mut Cx,
        id: usize,
        result: Result<Saved, String>,
    ) {
        let s = &mut self.following;
        if s.id != id || !s.open || !s.blacklist {
            return;
        }
        s.busy = false;
        match result {
            Err(error) => self.notices.push_back(imports::Notice::Error(error)),
            Ok(saved) => {
                self.setup_hints.explore_blacklist = Some(saved.list.apply_to_explore);
                self.blacklist = saved.list.tags.iter().cloned().collect();
                s.blocked = Some(saved.list);
                s.scrollbar.measured = None;
                s.after_write(cx, saved.added, saved.saved, saved.undo);
            }
        }
        self.area.redraw(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn paste_and_undo_preserve_other_changes_and_independent_targets() {
        let dir = tempfile::tempdir().unwrap();
        let db = core::db::Database::open(dir.path(), &dir.path().join("library")).unwrap();
        let first = Job::Add(" Wolf, fox\nFOX   blue_eyes".into())
            .run_blacklist(&db)
            .await
            .unwrap();
        assert_eq!(first.list.tags, ["wolf", "fox", "blue_eyes"]);
        let undo = Job::Remove("fox".into())
            .run_blacklist(&db)
            .await
            .unwrap()
            .undo
            .unwrap();
        Job::Save(vec!["blue_eyes wolf,cat".into()])
            .run_blacklist(&db)
            .await
            .unwrap();
        Job::Target(Target::Library)
            .run_blacklist(&db)
            .await
            .unwrap();
        Job::Target(Target::Explore)
            .run_blacklist(&db)
            .await
            .unwrap();
        let saved = undo.run_blacklist(&db).await.unwrap();
        assert_eq!(saved.list.tags, ["fox", "blue_eyes", "wolf", "cat"]);
        assert!(saved.list.apply_to_gallery);
        assert!(!saved.list.apply_to_explore && !saved.list.apply_to_subscriptions);
    }
}

use super::*;
use gooncave_core::{db::Database, files};

pub(in crate::app) const LIBRARY_SITE: &str = "library";

pub(in crate::app) fn unavailable(post: &Post, offline: bool) -> bool {
    offline && post.site_id == LIBRARY_SITE && post.library_location.as_deref() != Some("LOCAL")
}

#[derive(Default)]
pub(in crate::app) struct State {
    pending: Option<(usize, usize, String)>,
    from_quality: bool,
    pub(in crate::app) library: Option<Vec<File>>,
    deleting: HashMap<String, String>,
    deleted: HashSet<String>,
}

impl State {
    fn restore(&mut self, current: &[File]) -> Option<Vec<File>> {
        let mut library = self.library.take()?;
        if let Some(viewed) = current.first() {
            if let Some(file) = library.iter_mut().find(|file| file.id == viewed.id) {
                file.stars = viewed.stars;
                file.next_star_at.clone_from(&viewed.next_star_at);
            }
        }
        Some(library)
    }
}

fn reset_history_filters(explore: &mut super::State) {
    explore.query.window = crate::explore::Window::All;
    explore.query.tags.clear();
    explore.draft.clear();
    explore.sync = true;
}

pub(in crate::app) async fn lookup(db: &Database, id: String) -> Result<File, String> {
    let list = files::list_files(
        db,
        HashMap::from([("fileId".into(), id.clone()), ("limit".into(), "1".into())]),
    )
    .await
    .map_err(|error| error.to_string())?;
    let page: crate::library::Page = serde_json::from_value(list)
        .map_err(|error| format!("Could not read the file: {error}"))?;
    page.files
        .into_iter()
        .find(|file| file.id == id)
        .ok_or_else(|| "This file is no longer in the Library.".to_owned())
}

impl Gallery {
    pub(in crate::app) fn local_history_viewer(&self) -> bool {
        self.explore.local_history.library.is_some()
    }

    pub(in crate::app) fn local_history_delete_undo_visible(&self) -> bool {
        self.explore.open
            && self.explore.history()
            && !self.explore.local_history.deleting.is_empty()
    }

    pub(in crate::app) fn local_history_file_hidden(&self, post: &Post) -> bool {
        if post.site_id != LIBRARY_SITE {
            return false;
        }
        let id = post.library_file_id.as_deref().unwrap_or(&post.remote_id);
        let state = &self.explore.local_history;
        state.deleted.contains(id) || state.deleting.values().any(|entry| entry == id)
    }

    pub(in crate::app) fn track_local_history_delete(&mut self, sha: String, id: String) {
        if self.local_history_viewer() {
            self.explore.local_history.deleting.insert(sha, id);
        }
    }

    pub(in crate::app) fn finish_local_history_delete(&mut self, sha: &str, deleted: bool) {
        let state = &mut self.explore.local_history;
        if let Some(id) = state.deleting.remove(sha) {
            if deleted {
                state.deleted.insert(id);
            }
        }
    }

    pub(in crate::app) fn open_local_history_file(&mut self, cx: &mut Cx, id: String) {
        let generation = self.explore.generation;
        if self.explore.local_history.pending.as_ref().is_some_and(
            |(pending_generation, token, pending)| {
                *pending_generation == generation
                    && *token == self.explore.detail_sequence
                    && *pending == id
            },
        ) {
            return;
        }
        if let Some(timer) = self.explore.debounce.take() {
            cx.stop_timer(timer);
        }
        self.explore.editing = false;
        self.completion.dismiss(cx, true);
        let token = self.explore.detail_sequence.wrapping_add(1);
        self.explore.detail_sequence = token;
        self.explore.local_history.from_quality = self.settings.open && self.settings.extra;
        self.explore.local_history.pending = Some((generation, token, id.clone()));
        self.request(cx, Request::OpenHistoryFile(generation, token, id));
        self.area.redraw(cx);
    }

    pub(in crate::app) fn local_history_file_reply(
        &mut self,
        cx: &mut Cx,
        generation: usize,
        token: usize,
        result: Result<File, String>,
    ) {
        if generation != self.explore.generation
            || token != self.explore.detail_sequence
            || self.accounts.open
            || if self.explore.local_history.from_quality {
                !self.settings.open || !self.settings.extra
            } else {
                !self.explore.open || !self.explore.history() || self.settings.open
            }
        {
            return;
        }
        let Some((_, _, id)) =
            self.explore
                .local_history
                .pending
                .take()
                .filter(|(pending_generation, pending, _)| {
                    *pending_generation == generation && *pending == token
                })
        else {
            return;
        };
        match result {
            Ok(file) if file.id == id && !self.viewer_sha_hidden(&file.sha256) => {
                if self.explore.detail.is_some() {
                    self.close_explore_detail(cx);
                }
                if self.detail.is_some() {
                    self.close(cx);
                }
                let library = std::mem::replace(&mut self.files, vec![file]);
                self.explore.open = false;
                self.open(cx, 0);
                if self.detail.is_some() {
                    if self.explore.local_history.from_quality {
                        self.settings.open = false;
                    }
                    self.explore.local_history.library = Some(library);
                    cx.set_key_focus(self.area);
                } else {
                    self.files = library;
                    self.explore.open = !self.explore.local_history.from_quality;
                }
            }
            Ok(_) => self.notices.push_back(imports::Notice::Error(
                "This file is no longer available.".into(),
            )),
            Err(error) => self.notices.push_back(imports::Notice::Error(error)),
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn restore_local_history(&mut self, cx: &mut Cx, return_to_history: bool) {
        if let Some(library) = self.explore.local_history.restore(&self.files) {
            self.files = library;
            if std::mem::take(&mut self.explore.local_history.from_quality) {
                if return_to_history {
                    self.chrome.settings = true;
                    self.settings.open_extra = true;
                }
                self.area.redraw(cx);
                return;
            }
            self.explore.open = true;
            if return_to_history {
                reset_history_filters(&mut self.explore);
                self.restart_explore(cx);
            } else {
                self.area.redraw(cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(id: &str, stars: i32) -> File {
        serde_json::from_value(json!({"id":id,"path":id,"sha256":id,"stars":stars})).unwrap()
    }

    #[test]
    fn only_library_originals_missing_from_this_device_are_unavailable_offline() {
        let post = |site: &str, location: Option<&str>| -> Post {
            serde_json::from_value(serde_json::json!({
                "remoteId":"file", "siteId":site, "siteName":"Gallery", "engine":"library",
                "sourceUrl":"", "tags":[], "read":true, "favorited":false,
                "favoriteDeclined":false, "libraryLocation":location
            }))
            .unwrap()
        };
        assert!(unavailable(&post(LIBRARY_SITE, Some("REMOTE")), true));
        assert!(unavailable(&post(LIBRARY_SITE, None), true));
        assert!(!unavailable(&post(LIBRARY_SITE, Some("LOCAL")), true));
        assert!(!unavailable(&post(LIBRARY_SITE, Some("REMOTE")), false));
        assert!(!unavailable(&post("site", Some("REMOTE")), true));
    }

    #[test]
    fn restoring_the_library_keeps_its_order_and_reconciles_the_viewed_file_without_inserting_it() {
        let mut state = State {
            library: Some(vec![file("other", 0), file("opened", 1)]),
            ..Default::default()
        };
        let files = state.restore(&[file("opened", 2)]).unwrap();
        assert_eq!(files, [file("other", 0), file("opened", 2)]);
        state.library = Some(files);
        let files = state.restore(&[file("outside-filter", 4)]).unwrap();
        assert_eq!(files, [file("other", 0), file("opened", 2)]);
        assert!(state.restore(&[]).is_none());
    }

    #[test]
    fn history_return_resets_the_transient_filters_without_losing_site_selection_or_undo() {
        let mut explore = super::super::State {
            query: crate::explore::Query {
                window: crate::explore::Window::Week,
                tags: "cloud".into(),
                site_ids: Some(vec!["site".into()]),
                ..Default::default()
            },
            draft: "cloud".into(),
            ..Default::default()
        };
        explore
            .local_history
            .deleting
            .insert("hash".into(), "file".into());
        reset_history_filters(&mut explore);
        assert!(explore.sync);
        assert!(explore.draft.is_empty());
        assert!(explore.query.tags.is_empty());
        assert_eq!(explore.query.window, crate::explore::Window::All);
        assert_eq!(explore.query.site_ids.as_deref().unwrap(), ["site"]);
        assert_eq!(explore.local_history.deleting["hash"], "file");
    }
}

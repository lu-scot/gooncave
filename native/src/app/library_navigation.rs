use super::explore::detail::PoolAction;
use super::library_sections::LibrarySectionAction;
use super::worker::LibraryRead;
use super::*;
use crate::explore::Post;

#[derive(Default)]
pub(super) struct LibraryNavigation {
    pub(super) library: Option<Vec<File>>,
    pending: Option<Aside>,
    anchor: Option<String>,
    sequence: usize,
}

struct Aside {
    token: usize,
    anchor: String,
    post: Post,
    poster: Option<Texture>,
}

impl Gallery {
    pub(super) fn restore_library_navigation(&mut self) {
        self.library_navigation.pending = None;
        self.library_navigation.anchor = None;
        let Some(mut library) = self.library_navigation.library.take() else {
            return;
        };
        if let Some(viewed) = self.files.first() {
            if let Some(file) = library.iter_mut().find(|file| file.id == viewed.id) {
                file.stars = viewed.stars;
                file.next_star_at.clone_from(&viewed.next_star_at);
            }
        }
        self.files = library;
    }

    pub(super) fn library_step_origin(&self, index: usize) -> (&[File], Option<usize>) {
        let Some(library) = &self.library_navigation.library else {
            return (&self.files, Some(index));
        };
        let index = self
            .library_navigation
            .anchor
            .as_ref()
            .and_then(|id| library.iter().position(|file| &file.id == id));
        (library, index)
    }

    fn library_anchor_destination(&self, anchor: &str, step: isize) -> Option<usize> {
        let index = self.files.iter().position(|file| file.id == anchor)?;
        self.viewer_step_index(index, step)
    }

    pub(super) fn can_step_from_library_anchor(&self, anchor: &str, step: isize) -> bool {
        self.library_anchor_destination(anchor, step).is_some()
    }

    pub(super) fn step_from_library_anchor(&mut self, cx: &mut Cx, anchor: &str, step: isize) {
        if let Some(next) = self.library_anchor_destination(anchor, step) {
            self.close_explore(cx);
            self.open(cx, next);
            self.area.redraw(cx);
        }
    }

    pub(super) fn open_library_list_file(&mut self, cx: &mut Cx, index: usize) {
        if self.library_navigation.library.is_some() {
            self.close(cx);
        }
        self.open(cx, index);
    }

    pub(super) fn library_section_action(&mut self, cx: &mut Cx, action: LibrarySectionAction) {
        let Some(detail) = &mut self.detail else {
            return;
        };
        match action {
            LibrarySectionAction::Related(index) => {
                let Some(entry) = detail.sections.related.posts.get(index) else {
                    return;
                };
                let poster = detail
                    .sections
                    .related
                    .images
                    .get(&index)
                    .cloned()
                    .flatten();
                let post = entry.post.clone();
                self.open_library_neighbor(cx, post, poster);
            }
            LibrarySectionAction::Pool(action) => {
                let index = match action {
                    PoolAction::Open(index)
                    | PoolAction::Previous(index)
                    | PoolAction::Next(index) => index,
                };
                let Some(pool) = detail.sections.pools.items.get(index).cloned() else {
                    return;
                };
                match action {
                    PoolAction::Open(_) => {
                        self.close_viewer(cx, false);
                        self.open_library_pool(cx, pool.site_id, pool.pool_id, pool.name);
                    }
                    PoolAction::Previous(_) | PoolAction::Next(_) => {
                        let id = if matches!(action, PoolAction::Previous(_)) {
                            pool.prev_id
                        } else {
                            pool.next_id
                        };
                        if let Some(id) = id.filter(|_| !detail.sections.pools.busy) {
                            detail.sections.pools.busy = true;
                            let read = LibraryRead::Post(pool.site_id, id, self.offline);
                            let generation = detail.generation;
                            self.request(cx, Request::LibraryRead(generation, read));
                        }
                    }
                }
            }
        }
        self.area.redraw(cx);
    }

    pub(super) fn open_library_neighbor(
        &mut self,
        cx: &mut Cx,
        post: Post,
        poster: Option<Texture>,
    ) {
        let Some(detail) = &self.detail else {
            return;
        };
        let anchor = self
            .library_navigation
            .anchor
            .clone()
            .unwrap_or_else(|| detail.file_id.clone());
        let Some(id) = post.library_file_id.as_deref() else {
            self.open_remote_library_neighbor(cx, anchor, post, poster);
            return;
        };
        if id == detail.file_id {
            return;
        }
        let (library, _) = self.library_step_origin(detail.index);
        if let Some(file) = library.iter().find(|file| file.id == id) {
            if !self.viewer_sha_hidden(&file.sha256) {
                self.show_library_aside(cx, anchor, file.clone());
                return;
            }
        }
        let generation = detail.generation;
        self.library_navigation.sequence = self.library_navigation.sequence.wrapping_add(1);
        let token = self.library_navigation.sequence;
        let id = id.to_owned();
        self.library_navigation.pending = Some(Aside {
            token,
            anchor,
            post,
            poster,
        });
        self.request(
            cx,
            Request::LibraryRead(generation, LibraryRead::File(token, id)),
        );
    }

    pub(super) fn library_aside_reply(
        &mut self,
        cx: &mut Cx,
        generation: usize,
        token: usize,
        result: Result<File, String>,
    ) {
        if !self
            .detail
            .as_ref()
            .is_some_and(|detail| detail.generation == generation)
            || !self
                .library_navigation
                .pending
                .as_ref()
                .is_some_and(|aside| aside.token == token)
        {
            return;
        }
        let aside = self.library_navigation.pending.take().unwrap();
        match result {
            Ok(file) if !self.viewer_sha_hidden(&file.sha256) => {
                self.show_library_aside(cx, aside.anchor, file)
            }
            result => {
                if let Err(error) = result {
                    gooncave_core::eprintln!(
                        "[developer] Could not open a saved related file: {error}"
                    );
                }
                self.open_remote_library_neighbor(cx, aside.anchor, aside.post, aside.poster);
            }
        }
    }

    fn show_library_aside(&mut self, cx: &mut Cx, anchor: String, file: File) {
        self.close_viewer(cx, false);
        let library = std::mem::replace(&mut self.files, vec![file]);
        self.open(cx, 0);
        if self.detail.is_some() {
            self.library_navigation.anchor = Some(anchor);
            self.library_navigation.library = Some(library);
        } else {
            self.files = library;
        }
        self.area.redraw(cx);
    }

    fn open_remote_library_neighbor(
        &mut self,
        cx: &mut Cx,
        anchor: String,
        post: Post,
        poster: Option<Texture>,
    ) {
        self.close_viewer(cx, false);
        self.open_library_post(cx, anchor, post, poster);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(id: &str) -> File {
        serde_json::from_value(serde_json::json!({
            "id": id, "sha256": id, "path": format!("{id}.png")
        }))
        .unwrap()
    }

    #[test]
    fn a_related_file_keeps_navigation_anchored_and_restores_its_updated_stars() {
        let mut cx = Cx::new(Box::new(|_, _| {}));
        let mut gallery = cx.with_vm(Gallery::script_new);
        gallery.files = ["left", "anchor", "right", "related"]
            .into_iter()
            .map(file)
            .collect();
        let related = gallery.files[3].clone();
        gallery.open(&mut cx, 1);
        gallery.show_library_aside(&mut cx, "anchor".into(), related);

        assert_eq!(gallery.detail.as_ref().unwrap().file_id, "related");
        assert_eq!(gallery.viewer_step_index(0, -1), Some(0));
        assert_eq!(gallery.viewer_step_index(0, 1), Some(2));
        gallery.files[0].stars = Some(2);
        gallery.files[0].next_star_at = Some("2027-01-01T00:00:00Z".into());
        gallery.close(&mut cx);

        let ids: Vec<_> = gallery.files.iter().map(|file| file.id.as_str()).collect();
        assert_eq!(ids, ["left", "anchor", "right", "related"]);
        assert_eq!(gallery.files[1].stars, None);
        assert_eq!(gallery.files[3].stars, Some(2));
        assert_eq!(
            gallery.files[3].next_star_at.as_deref(),
            Some("2027-01-01T00:00:00Z")
        );
        assert_eq!(gallery.viewer_step_index(3, -1), Some(2));
    }

    #[test]
    fn a_related_file_outside_the_loaded_page_leaves_the_original_page_unchanged() {
        let mut cx = Cx::new(Box::new(|_, _| {}));
        let mut gallery = cx.with_vm(Gallery::script_new);
        let page = vec![file("anchor"), file("next")];
        gallery.files = page.clone();
        gallery.open(&mut cx, 0);
        gallery.show_library_aside(&mut cx, "anchor".into(), file("off-page"));

        assert_eq!(gallery.detail.as_ref().unwrap().file_id, "off-page");
        assert_eq!(gallery.viewer_step_index(0, -1), None);
        assert_eq!(gallery.viewer_step_index(0, 1), Some(1));
        gallery.files[0].stars = Some(7);
        gallery.close(&mut cx);

        assert_eq!(gallery.files, page);
    }
}

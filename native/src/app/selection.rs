use super::chrome::bar::{Bar, Choice};
use super::{App, File, Gallery};
use makepad_widgets::*;
use std::collections::HashSet;

const HOLD_SECONDS: f64 = 0.5;
pub(super) const PRESS_SLOP: f64 = 10.;

#[derive(Default)]
pub(super) struct Selection {
    pub(super) bar: Bar,
    pub(super) flows: std::collections::HashMap<String, std::time::Instant>,
    pub(super) frame: NextFrame,
    pub(super) ids: HashSet<String>,
    press: Option<(Timer, String)>,
    pub(super) consumed: bool,
}

impl Selection {
    pub(super) fn toggle(&mut self, id: String) {
        self.flows.insert(id.clone(), std::time::Instant::now());
        if !self.ids.remove(&id) {
            self.ids.insert(id);
        }
    }

    pub(super) fn cancel(&mut self, cx: &mut Cx) {
        if let Some((timer, _)) = self.press.take() {
            cx.stop_timer(timer);
        }
    }

    pub(super) fn begin(&mut self, cx: &mut Cx, id: String) {
        self.press = Some((cx.start_timeout(HOLD_SECONDS), id));
    }

    pub(super) fn hold(&mut self, event: &Event) -> bool {
        if self
            .press
            .as_ref()
            .is_some_and(|(timer, _)| timer.is_event(event).is_some())
        {
            if let Some((_, id)) = self.press.take() {
                self.toggle(id);
                self.consumed = true;
                return true;
            }
        }
        false
    }

    pub(super) fn clear(&mut self, cx: &mut Cx) {
        self.cancel(cx);
        let now = std::time::Instant::now();
        self.flows.extend(self.ids.drain().map(|id| (id, now)));
        self.bar = Bar::default();
        self.consumed = true;
    }

    pub(super) fn reconcile(&mut self, files: &[File]) {
        if self.ids.is_empty() {
            return;
        }
        let loaded: HashSet<_> = files.iter().map(|f| &f.id).collect();
        self.ids.retain(|id| loaded.contains(id));
    }
}

impl Gallery {
    pub(super) fn tile_at(&self, abs: Vec2d) -> Option<usize> {
        if !self.viewport.contains(abs) || self.main_page() && self.chrome.covers_header(abs) {
            return None;
        }
        let pos = abs - self.viewport.pos + dvec2(0., self.grid_scroll);
        self.grid
            .as_ref()?
            .visible(pos.y, pos.y + 1.)
            .find(|t| {
                !self.viewer_file_hidden(t.index)
                    && t.y <= pos.y
                    && pos.x >= t.x
                    && pos.x < t.x + t.width
            })
            .map(|t| t.index)
    }

    pub(super) fn start_press(&mut self, cx: &mut Cx, abs: Vec2d) {
        self.selection.cancel(cx);
        self.selection.consumed = false;
        if !self.trash.open
            && !self
                .chrome
                .notice
                .is_some_and(|(bounds, _)| bounds.contains(abs))
            && self.bulk.adding.is_none()
            && self.detail.is_none()
            && if self.selection.ids.is_empty() {
                !self.chrome.blocks_press(self.area.rect(cx), abs)
            } else {
                !self.selection.bar.blocks(abs) && !self.chrome.filters && !self.chrome.drawer
            }
            && !self.pinching
            && !self.completion.visible()
        {
            if let Some(index) = self.tile_at(abs) {
                self.selection.begin(cx, self.files[index].id.clone());
            }
        }
    }

    pub(super) fn hold_event(&mut self, cx: &mut Cx, event: &Event) {
        if matches!(
            event,
            Event::Pause | Event::FingerCancel(_) | Event::Scroll(_)
        ) {
            self.selection.cancel(cx);
            if !self.points.is_empty() {
                self.selection.consumed = true;
            }
            if matches!(event, Event::Pause) {
                self.points.clear();
            }
        }
        if self.selection.hold(event) {
            self.area.redraw(cx);
        }
    }
}

impl App {
    pub(super) fn selection_bar(
        &self,
        cx: &mut Cx,
        event: &Event,
        gallery: &mut Gallery,
        was_editing: bool,
    ) {
        if gallery.explore.open {
            return;
        }
        let selection = &mut gallery.selection;
        if !was_editing && gallery.bulk.adding.is_none() && !selection.ids.is_empty() {
            let mut exit = super::dismiss_requested(event);
            if let Event::Actions(actions) = event {
                exit |= Choice::Cancel.clicked(actions);
                if Choice::All.clicked(actions) {
                    for (index, file) in gallery.files.iter().enumerate() {
                        if !gallery.viewer_file_hidden(index)
                            && !gallery.selection.ids.contains(&file.id)
                        {
                            gallery.selection.toggle(file.id.clone())
                        }
                    }
                    gallery.area.redraw(cx);
                }
            }
            let selection = &mut gallery.selection;
            if exit && selection.bar.open {
                selection.bar.open = false;
                gallery.area.redraw(cx);
                return;
            }
            if exit {
                selection.clear(cx);
                gallery.area.redraw(cx);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_only_selected_files_still_loaded_after_search() {
        let mut state = Selection::default();
        for id in ["a", "b", "c", "b"] {
            state.toggle(id.into());
        }
        let files: Vec<File> = serde_json::from_str(
            r#"[{"id":"b","path":"1","sha256":"b"},{"id":"a","path":"2","sha256":"a"}]"#,
        )
        .unwrap();
        state.reconcile(&files);
        assert_eq!(state.ids, HashSet::from(["a".into()]));
        state.reconcile(&[]);
        assert!(state.ids.is_empty());
    }
}

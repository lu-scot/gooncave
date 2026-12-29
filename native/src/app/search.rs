use super::{Gallery, Request};
use crate::completion::{active, replace, Suggestion};
use makepad_widgets::makepad_platform::event::TouchState;
use makepad_widgets::*;

const SUGGEST_DELAY: f64 = 0.05;
pub(super) const SEARCH_DELAY: f64 = 1.;
const ROW: f64 = 24. + 2. * 0.35 * 16.;
const INSET: f64 = 5.;
const RECENT_CAPTION: f64 = 26.;
const MAX_HEIGHT: f64 = 256.;
const SCROLLBAR: f64 = 15.;

type PostLinkResult = Result<Option<Box<crate::explore::Post>>, String>;

#[derive(Default)]
pub(super) struct PostLink {
    revision: usize,
    pending: Option<PendingPostLink>,
}

struct PendingPostLink {
    text: String,
    explore: Option<usize>,
    close: bool,
    reply: Option<PostLinkResult>,
}

impl PostLink {
    fn queue(&mut self, text: &str, explore: Option<usize>, close: bool) -> Option<usize> {
        if let Some(pending) = &mut self.pending {
            if pending.text == text && pending.explore == explore {
                pending.close |= close;
                return None;
            }
        }
        self.revision = self.revision.wrapping_add(1);
        self.pending = Some(PendingPostLink {
            text: text.to_owned(),
            explore,
            close,
            reply: None,
        });
        Some(self.revision)
    }

    fn receive(&mut self, revision: usize, reply: PostLinkResult) {
        if let Some(pending) = &mut self.pending {
            if revision == self.revision {
                pending.reply = Some(reply);
            }
        }
    }
}

#[test]
fn post_link_submit_coalesces_and_new_search_drops_the_older_reply() {
    let mut link = PostLink::default();
    let text = "https://example.test/posts/7";
    let first = link.queue(text, Some(1), false).unwrap();
    assert_eq!(link.queue(text, Some(1), true), None);
    assert!(link.pending.as_ref().unwrap().close);

    let second = link.queue(text, Some(2), false).unwrap();
    link.receive(first, Err("reply from the prior view".into()));
    assert!(link.pending.as_ref().unwrap().reply.is_none());
    link.receive(second, Ok(None));
    assert!(matches!(link.pending.unwrap().reply, Some(Ok(None))));
}

#[derive(Default)]
pub(super) struct Completion {
    revision: usize,
    caret: usize,
    suggest: Option<Timer>,
    search: Option<Timer>,
    options: Vec<Suggestion>,
    selected: Option<usize>,
    recent: bool,
    pick: bool,
    failed: bool,
    bounds: Option<Rect>,
    offset: f64,
    drag: Option<(Vec2d, f64)>,
    hidden: bool,
    reveal: bool,
}

fn stop(cx: &mut Cx, timer: &mut Option<Timer>) {
    if let Some(t) = timer.take() {
        cx.stop_timer(t);
    }
}

impl Completion {
    pub(super) fn visible(&self) -> bool {
        !self.hidden && !self.options.is_empty()
    }
    pub(super) fn dismiss(&mut self, cx: &mut Cx, cancel_search: bool) {
        stop(cx, &mut self.suggest);
        if cancel_search {
            stop(cx, &mut self.search);
        }
        self.revision = self.revision.wrapping_add(1);
        self.options.clear();
        self.hidden = false;
        self.bounds = None;
        self.offset = 0.;
        self.drag = None;
        self.reveal = false;
        self.selected = None;
        self.recent = false;
        self.pick = false;
        self.failed = false;
    }

    pub(super) fn receive(&mut self, revision: usize, items: Result<Vec<Suggestion>, String>) {
        if revision != self.revision {
            return;
        }
        match items {
            Ok(items) => {
                self.selected = (!items.is_empty()).then_some(0);
                self.options = items;
            }
            Err(e) => {
                eprintln!("[developer] Cannot load tag suggestions: {e}");
                self.failed = true;
            }
        }
    }

    pub(super) fn key(&mut self, key: KeyCode) -> bool {
        let n = self.options.len();
        if n == 0 {
            return false;
        }
        if self.hidden {
            if key != KeyCode::ArrowDown {
                return false;
            }
            self.hidden = false;
            return true;
        }
        match key {
            KeyCode::ArrowDown => self.selected = Some(self.selected.map_or(0, |i| (i + 1) % n)),
            KeyCode::ArrowUp => {
                self.selected = Some(self.selected.map_or(n - 1, |i| (i + n - 1) % n))
            }
            KeyCode::ReturnKey | KeyCode::NumpadEnter if self.selected.is_some() => {
                self.pick = true
            }
            KeyCode::Escape => {
                self.hidden = true;
                self.bounds = None;
                self.drag = None;
            }
            _ => return false,
        }
        self.reveal = true;
        true
    }

    pub(super) fn suggestions(&self, input: Rect, in_prompt: bool) -> Rect {
        let height = (self.content_height() + 2. * INSET).min(MAX_HEIGHT);
        Rect {
            pos: input.pos
                + dvec2(
                    0.,
                    if in_prompt {
                        input.size.y + 4.
                    } else {
                        -height - 4.
                    },
                ),
            size: dvec2(input.size.x, height),
        }
    }

    fn caption_height(&self) -> f64 {
        if self.recent {
            RECENT_CAPTION
        } else {
            0.
        }
    }

    fn content_height(&self) -> f64 {
        self.caption_height() + ROW * self.options.len().max(usize::from(self.failed)) as f64
    }

    fn refresh_recents(&mut self, searches: &[String]) -> bool {
        if self.options.iter().map(|item| &item.tag).eq(searches) {
            return false;
        }
        let selected = self
            .selected
            .and_then(|i| self.options.get(i))
            .map(|item| &item.tag);
        self.selected = selected.and_then(|name| searches.iter().position(|search| search == name));
        self.options = searches
            .iter()
            .map(|search| Suggestion {
                tag: search.clone(),
                files: 0,
            })
            .collect();
        true
    }
    fn layout(&mut self, frame: Rect, input: Rect, in_prompt: bool) -> Rect {
        let mut r = self.suggestions(input, in_prompt);
        let room = if in_prompt {
            frame.pos.y + frame.size.y - r.pos.y
        } else {
            input.pos.y - 4. - frame.pos.y
        };
        r.size.y = r.size.y.min(room.max(0.));
        if !in_prompt {
            r.pos.y = input.pos.y - 4. - r.size.y;
        }
        let inner = (r.size.y - 2. * INSET).max(0.);
        if self.reveal {
            if let Some(selected) = self.selected {
                let top = self.caption_height() + selected as f64 * ROW;
                self.offset = self.offset.min(top).max(top + ROW - inner);
            }
            self.reveal = false;
        }
        self.offset = self
            .offset
            .clamp(0., (self.content_height() - inner).max(0.));
        self.bounds = Some(r);
        r
    }
    fn index(&self, point: Vec2d) -> Option<usize> {
        let r = self.bounds?;
        let pos = point - r.pos;
        let width = r.size.x
            - if self.content_height() > r.size.y - 2. * INSET {
                SCROLLBAR
            } else {
                0.
            };
        if pos.x < INSET || pos.x >= width - INSET || pos.y < INSET || pos.y >= r.size.y - INSET {
            return None;
        }
        let y = pos.y - INSET + self.offset - self.caption_height();
        if y < 0. {
            return None;
        }
        let index = (y / ROW) as usize;
        (index < self.options.len()).then_some(index)
    }
    pub(super) fn hover(&mut self, point: Vec2d) -> bool {
        if let Some(i) = self.index(point).filter(|&i| Some(i) != self.selected) {
            self.selected = Some(i);
            return true;
        }
        false
    }
    pub(super) fn cancel_drag(&mut self) {
        self.drag = None;
    }

    pub(super) fn scroll_at(&mut self, point: Vec2d, dy: f64) -> bool {
        let Some(r) = self.bounds.filter(|r| r.contains(point)) else {
            return false;
        };
        self.offset =
            (self.offset + dy).clamp(0., (self.content_height() + 2. * INSET - r.size.y).max(0.));
        true
    }
    pub(super) fn tap(&mut self, point: Vec2d) -> bool {
        if let Some(i) = self.index(point) {
            self.selected = Some(i);
            self.pick = true;
        }
        self.bounds.is_some_and(|r| r.contains(point))
    }
}

pub(super) fn search_field_clicked(event: &Event, input: Rect) -> bool {
    match event {
        Event::MouseUp(event) => event.button == MouseButton::PRIMARY && input.contains(event.abs),
        Event::TouchUpdate(event) => event
            .touches
            .iter()
            .any(|point| point.state == TouchState::Stop && input.contains(point.abs)),
        _ => false,
    }
}

impl Gallery {
    pub(super) fn open_recent_searches(&mut self, cx: &mut Cx, input: &TextInputRef) -> bool {
        if !self.explore.open
            || !self.explore.editing
            || self.explore.history()
            || self.explore.subscriptions()
            || !input.text().trim().is_empty()
        {
            return false;
        }
        if !self.completion.recent {
            self.completion.dismiss(cx, false);
            self.completion.recent = true;
        }
        self.completion.caret = input.cursor().index;
        self.completion.hidden = false;
        self.completion.refresh_recents(&self.explore.recent);
        self.area.redraw(cx);
        self.completion.visible()
    }

    pub(super) fn dismiss_recent_searches(&mut self, cx: &mut Cx) {
        if self.completion.recent {
            self.completion.dismiss(cx, false);
            self.area.redraw(cx);
        }
    }

    pub(super) fn suggestion_gesture(&mut self, cx: &mut Cx, hit: &Hit) -> bool {
        let state = &mut self.completion;
        match hit {
            Hit::FingerDown(e)
                if e.device.is_primary_hit() && state.bounds.is_some_and(|r| r.contains(e.abs)) =>
            {
                cx.fingers.mark_press_as_keeping_key_focus(e.digit_id);
                state.drag = Some((e.abs, state.offset));
            }
            Hit::FingerMove(e) if state.drag.is_some() => {
                let (start, offset) = state.drag.unwrap();
                state.scroll_at(start, offset - state.offset + start.y - e.abs.y);
            }
            Hit::FingerUp(e) if state.drag.is_some() => {
                let (start, _) = state.drag.take().unwrap();
                if (start - e.abs).length() < super::AXIS_THRESHOLD
                    && state.index(start) == state.index(e.abs)
                {
                    state.tap(e.abs);
                }
            }
            _ => return false,
        }
        self.area.redraw(cx);
        true
    }

    pub(super) fn edit(&mut self, cx: &mut Cx, input: &TextInputRef, changed: bool) {
        if changed {
            self.post_link.pending = None;
        }
        self.completion.dismiss(cx, changed);
        self.completion.caret = input.cursor().index;
        if active(&input.text(), self.completion.caret).is_some() {
            self.completion.suggest = Some(cx.start_timeout(SUGGEST_DELAY));
        }
        if changed && self.bulk.adding.is_none() && !self.explore.open && !self.following.open {
            self.completion.search = Some(cx.start_timeout(SEARCH_DELAY));
        }
        self.area.redraw(cx);
    }

    pub(super) fn finish_pick(&mut self, cx: &mut Cx, input: &TextInputRef) {
        let state = &mut self.completion;
        if !state.pick {
            return;
        }
        let Some(item) = state.selected.and_then(|i| state.options.get(i)) else {
            state.pick = false;
            return;
        };
        if state.recent {
            self.explore.draft.clone_from(&item.tag);
            self.explore.sync = true;
            self.confirm_search(cx);
            return;
        }
        let next = replace(&input.text(), state.caret, &item.tag);
        state.dismiss(cx, true);
        if let Some((text, index)) = next {
            input.set_text(cx, &text);
            let mut cursor = input.cursor();
            cursor.index = index;
            input.set_cursor(cx, cursor, false);
            input.take_key_focus(cx);
            if self.following.open {
                self.following.draft = text;
                self.area.redraw(cx);
                return;
            }
            if self.explore.editing {
                self.explore.draft = text;
                self.explore_submit(cx, false);
                return;
            }
            if self.bulk.adding.is_some() {
                return;
            }
            let mut query = self.query.clone();
            query.tags = text.trim().to_owned();
            self.search(cx, query);
        }
    }

    pub(super) fn search_event(&mut self, cx: &mut Cx, event: &Event, input: &TextInputRef) {
        self.finish_pick(cx, input);
        if self.completion.recent && self.completion.refresh_recents(&self.explore.recent) {
            self.area.redraw(cx);
        }
        if matches!(event, Event::KeyUp(_) | Event::MouseUp(_))
            && self.completion.caret != input.cursor().index
        {
            self.edit(cx, input, false);
        }
        if self
            .completion
            .suggest
            .is_some_and(|t| t.is_event(event).is_some())
        {
            self.completion.suggest = None;
            let text = input.text();
            if let Some(range) = active(&text, self.completion.caret) {
                self.request(
                    cx,
                    Request::Suggest(
                        self.completion.revision,
                        text[range].to_owned(),
                        self.explore.open || self.following.open,
                    ),
                );
            }
        }
        if self
            .completion
            .search
            .is_some_and(|t| t.is_event(event).is_some())
        {
            self.completion.search = None;
            self.submit_library_search(cx, input.text().trim(), false, false);
        }
    }

    pub(super) fn submit_library_search(
        &mut self,
        cx: &mut Cx,
        text: &str,
        close: bool,
        refresh: bool,
    ) {
        if !self.start_post_link(cx, text, None, close) {
            self.apply_library_search(cx, text, close, refresh);
        }
    }

    fn apply_library_search(&mut self, cx: &mut Cx, text: &str, close: bool, refresh: bool) {
        if close {
            self.chrome.close_overlay(true);
            self.area.redraw(cx);
        }
        let mut query = self.query.clone();
        query.tags = text.to_owned();
        if query != self.query || refresh || (close && self.error.is_some()) {
            self.search(cx, query);
        }
    }

    pub(super) fn start_post_link(
        &mut self,
        cx: &mut Cx,
        text: &str,
        explore: Option<usize>,
        close: bool,
    ) -> bool {
        if !url::Url::parse(text).is_ok_and(|url| matches!(url.scheme(), "http" | "https")) {
            self.post_link.pending = None;
            return false;
        }
        if let Some(revision) = self.post_link.queue(text, explore, close) {
            self.request(
                cx,
                Request::SearchPostLink(revision, text.to_owned(), self.offline),
            );
        }
        true
    }

    pub(super) fn receive_post_link(&mut self, revision: usize, reply: PostLinkResult) {
        self.post_link.receive(revision, reply);
    }

    pub(super) fn finish_post_link(&mut self, cx: &mut Cx, input: &TextInputRef) {
        let Some(pending) = self.post_link.pending.as_ref() else {
            return;
        };
        let active = match pending.explore {
            Some(generation) => self.explore.search_edit_generation() == Some(generation),
            None => self.main_page() && !self.settings.open && self.chrome.showing_search(),
        };
        if !active || pending.text != input.text().trim() {
            self.post_link.pending = None;
            return;
        }
        if pending.reply.is_none() {
            return;
        }
        let PendingPostLink {
            text,
            explore,
            close,
            reply,
        } = self.post_link.pending.take().unwrap();
        let result = reply.unwrap();
        if matches!(result, Ok(None)) {
            if explore.is_some() {
                self.apply_explore_search(cx, text, close);
            } else {
                self.apply_library_search(cx, &text, close, false);
            }
            return;
        }

        self.completion.dismiss(cx, true);
        if explore.is_some() {
            self.explore.draft.clone_from(&self.explore.query.tags);
            input.set_text(cx, &self.explore.draft);
            self.explore.editing &= !close;
        } else {
            input.set_text(cx, &self.query.tags);
            if close {
                self.chrome.close_overlay(true);
            }
        }
        match result {
            Ok(Some(post)) if explore.is_some() => self.open_search_post(cx, *post),
            Ok(Some(post)) => self.open_library_search_post(cx, *post),
            Err(error) => {
                eprintln!("[developer] Opening a searched post link failed");
                self.notices
                    .push_back(super::imports::Notice::Error(format!(
                        "Could not open that post: {error}"
                    )));
            }
            Ok(None) => {}
        }
        self.area.redraw(cx);
    }

    pub(super) fn draw_completions(
        &mut self,
        cx: &mut Cx2d,
        frame: Rect,
        input: Rect,
        in_prompt: bool,
    ) {
        let colors = self.palette();
        let state = &mut self.completion;
        if !state.visible() && !state.failed {
            state.bounds = None;
            return;
        }
        let rect = state.layout(frame, input, in_prompt);
        let inner = rect.size.y - 2. * INSET;
        if inner <= 0. {
            return;
        }
        self.suggestion_surface.color = Vec4f::from_u32(colors.outline);
        self.suggestion_surface.draw_abs(cx, rect);
        self.suggestion_surface.color = Vec4f::from_u32(colors.popover);
        self.suggestion_surface.draw_abs(
            cx,
            Rect {
                pos: rect.pos + dvec2(1., 1.),
                size: rect.size - dvec2(2., 2.),
            },
        );
        let origin = rect.pos + dvec2(INSET, INSET);
        let mut width = rect.size.x - 2. * INSET;
        if state.content_height() > inner {
            width -= SCROLLBAR;
            let scale = inner / state.content_height();
            self.capsule.color = Vec4f::from_u32(colors.button_hover);
            self.capsule.draw_abs(
                cx,
                Rect {
                    pos: origin + dvec2(width + 5., state.offset * scale),
                    size: dvec2(6., inner * scale),
                },
            );
        }
        cx.begin_turtle(
            Walk {
                abs_pos: Some(origin),
                width: Size::Fixed(width.max(0.)),
                height: Size::Fixed(inner),
                ..Default::default()
            },
            Layout::default(),
        );
        let previous = (self.empty_text.color, self.empty_label.color);
        self.empty_text.color = Vec4f::from_u32(colors.foreground);
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        if state.failed {
            self.empty_label.draw_abs(
                cx,
                origin + dvec2(8., 9.),
                "Suggestions unavailable. Type again.",
            );
        }
        if state.recent && state.offset < RECENT_CAPTION {
            self.empty_label
                .draw_abs(cx, origin + dvec2(8., 4. - state.offset), "Recent searches");
        }
        for (i, item) in state.options.iter().enumerate() {
            let y = state.caption_height() + ROW * i as f64 - state.offset;
            if y + ROW <= 0. || y >= inner {
                continue;
            }
            let pos = origin + dvec2(0., y);
            if Some(i) == state.selected {
                self.confirm_button.color = Vec4f::from_u32(colors.button_hover);
                self.confirm_button.draw_abs(
                    cx,
                    Rect {
                        pos,
                        size: dvec2(width, ROW),
                    },
                );
            }
            let mut available = width - 16.;
            if item.files > 0 {
                let count = item.files.to_string();
                let w = self
                    .empty_label
                    .layout(cx, 0., 0., None, false, Align::default(), &count)
                    .size_in_lpxs
                    .width as f64;
                self.empty_label
                    .draw_abs(cx, pos + dvec2(width - 8. - w, 9.), &count);
                available -= w + 8.;
            }
            let (label, _) = super::chrome::fit_label(&item.tag, available, |s| {
                self.empty_text
                    .layout(cx, 0., 0., None, false, Align::default(), s)
                    .size_in_lpxs
                    .width as f64
            });
            self.empty_text.draw_abs(cx, pos + dvec2(8., 6.), &label);
        }
        (self.empty_text.color, self.empty_label.color) = previous;
        cx.end_turtle();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tag_prompt_suggestions_keep_title_and_close_button_clear() {
        let mut state = Completion::default();
        state.receive(
            0,
            Ok(vec![Suggestion {
                tag: "cat".into(),
                files: 1,
            }]),
        );
        let field = Rect {
            pos: dvec2(41., 397.),
            size: dvec2(308., 32.),
        };
        let menu = state.suggestions(field, true);
        let panel = state.suggestions(field, false);
        assert!(panel.pos.y + panel.size.y < field.pos.y);
        assert!(menu.pos.y >= field.pos.y + field.size.y);
        assert!(menu.contains(dvec2(50., 445.)));
    }

    #[test]
    fn short_viewport_keeps_keyboard_and_pointer_on_the_same_tag() {
        let mut state = Completion::default();
        state.receive(
            0,
            Ok((0..10)
                .map(|i| Suggestion {
                    tag: format!("sun_{i}"),
                    files: 1,
                })
                .collect()),
        );
        let frame = Rect {
            pos: dvec2(0., 24.),
            size: dvec2(390., 300.),
        };
        let input = Rect {
            pos: dvec2(41., 159.),
            size: dvec2(308., 32.),
        };
        assert!(state.key(KeyCode::ArrowUp));
        let menu = state.layout(frame, input, true);
        assert!(menu.pos.y + menu.size.y <= 324.);
        let bottom = menu.pos + dvec2(24., menu.size.y - 16.);
        assert_eq!(state.index(bottom), Some(9));
        assert!(state.scroll_at(bottom, -500.));
        let first = menu.pos + dvec2(24., 16.);
        assert!(state.hover(first));
        assert_eq!(state.selected, Some(0));
        assert!(state.key(KeyCode::Escape));
        assert!(!state.visible());
        assert!(!state.tap(first));
        assert!(state.key(KeyCode::ArrowDown));
        assert!(state.visible());
        state.layout(frame, input, true);
        assert!(state.tap(first));
        assert_eq!(state.selected, Some(0));
    }

    #[test]
    fn recent_caption_is_not_selectable_and_enter_needs_an_active_row() {
        let mut state = Completion {
            recent: true,
            ..Default::default()
        };
        let searches = ["blue fox score:>5", "~red ~orange"].map(String::from);
        assert!(state.refresh_recents(&searches));
        assert!(!state.refresh_recents(&searches));
        assert!(state.visible());
        assert_eq!(state.selected, None);
        assert!(!state.key(KeyCode::ReturnKey));
        let frame = Rect {
            pos: dvec2(0., 0.),
            size: dvec2(390., 844.),
        };
        let input = Rect {
            pos: dvec2(16., 690.),
            size: dvec2(358., 52.),
        };
        let menu = state.layout(frame, input, false);
        assert_eq!(state.index(menu.pos + dvec2(16., INSET + 4.)), None);
        assert_eq!(
            state.index(menu.pos + dvec2(16., INSET + RECENT_CAPTION + 4.)),
            Some(0)
        );
        assert!(state.key(KeyCode::ArrowDown));
        assert_eq!(state.selected, Some(0));
        assert!(state.key(KeyCode::ReturnKey));
        assert!(state.pick);
        let reordered = [searches[1].clone(), searches[0].clone()];
        assert!(state.refresh_recents(&reordered));
        assert_eq!(state.selected, Some(1));
        assert_eq!(state.options[1].tag, "blue fox score:>5");
    }

    #[test]
    fn ignores_outdated_matches_and_wraps_selection() {
        let mut state = Completion {
            revision: 2,
            ..Default::default()
        };
        state.receive(
            2,
            Ok(vec![
                Suggestion {
                    tag: "cat".into(),
                    files: 1,
                },
                Suggestion {
                    tag: "cats".into(),
                    files: 1,
                },
            ]),
        );
        state.receive(1, Ok(Vec::new()));
        assert!(state.key(KeyCode::ArrowUp));
        assert_eq!(state.selected, Some(1));
        assert!(state.key(KeyCode::ArrowDown));
        assert_eq!(state.selected, Some(0));
        state.bounds = Some(Rect {
            pos: dvec2(0., 0.),
            size: dvec2(220., 2. * ROW + 2. * INSET),
        });
        assert!(state.tap(dvec2(12., INSET + ROW + 1.)));
        assert!(state.pick);
        assert_eq!(state.selected, Some(1));
    }
}

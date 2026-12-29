use super::{
    active, lens, menu_row, menu_width, rect, viewport, Chrome, Filter, Gallery, Panel, WIDE,
};
use makepad_widgets::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Target {
    Menu,
    Nav(usize),
    CloseMenu,
    Add,
    Lens,
    Chip(usize),
    Remove(usize),
    Empty(super::empty::Action),
    More,
    Tile(usize),
    TilePlay(usize),
    TileSeek(usize),
    TileStar(usize),
    ClosePanel,
    Reset,
    Folder,
    Sync,
    Media(usize),
    Order(usize),
    Input,
    ClearSearch,
    UpdateOpen,
    UpdateClose,
    RetryNotice,
    SetupHint(super::super::setup_hint::Action),
}

use Target::*;

fn tile_key(id: &str) -> u64 {
    live_id!(library_file).str_append(id).0
}

fn tile_star_key(id: &str) -> u64 {
    live_id!(library_file_star).str_append(id).0
}

fn tile_play_key(id: &str) -> u64 {
    live_id!(library_file_play).str_append(id).0
}

fn tile_seek_key(id: &str) -> u64 {
    live_id!(library_file_seek).str_append(id).0
}

fn tile_label(file: &crate::library::File, stars_enabled: bool) -> String {
    let mut label = format!("Open {}", file.path);
    if file.media_type.as_deref() == Some("VIDEO") {
        label.push_str(" (video)");
    }
    if let Some(stars) = file.stars.filter(|&count| stars_enabled && count > 0) {
        label.push_str(&format!(
            ", {stars} {}",
            if stars == 1 { "star" } else { "stars" }
        ));
    }
    if file.has_relations {
        label.push_str(", has related posts");
    }
    if file.location_type.as_deref() == Some("REMOTE") {
        label.push_str(", not on this device");
    }
    label
}

impl Chrome {
    fn controls(
        &self,
        frame: Rect,
        reset: bool,
        stars: bool,
        offline: bool,
    ) -> Vec<(Target, Rect)> {
        let mut controls = Vec::new();
        if self.filters {
            let panel = Panel::new(frame, self.actions);
            controls.push((ClosePanel, panel.grabber()));
            if reset {
                controls.push((Reset, panel.reset()));
            }
            for (action, r) in panel.buttons() {
                controls.push((action.into(), r));
            }
            for i in 0..3 {
                if i == 2 && offline {
                    continue;
                }
                controls.push((Media(i), panel.segment(2, i, 3)));
            }
            let count = if stars { 4 } else { 3 };
            for i in 0..count {
                controls.push((Order(i), panel.segment(1, i, count)));
            }
            controls.push((Input, panel.editor(self.has_text)));
            if self.has_text {
                controls.push((ClearSearch, panel.clear()));
            }
            return controls;
        }
        if self.drawer || frame.size.x >= WIDE {
            for i in 0..5 {
                controls.push((Nav(i), menu_row(frame, i)));
            }
            if self.drawer {
                if let Some((open, close)) = self.update_targets {
                    controls.push((UpdateOpen, open));
                    controls.push((UpdateClose, close));
                }
                controls.push((
                    CloseMenu,
                    rect(
                        frame.pos + dvec2(menu_width(frame.size.x) - 52., 16.),
                        44.,
                        44.,
                    ),
                ));
                return controls;
            }
        } else {
            controls.push((
                Menu,
                rect(
                    dvec2(viewport(frame).pos.x - 8., self.header_end - 44.),
                    44.,
                    44.,
                ),
            ));
        }
        if !self.drawer {
            if let Some((open, close)) = self.update_targets {
                if open.size.y > 0. {
                    controls.push((UpdateOpen, open));
                }
                if close.size.y > 0. {
                    controls.push((UpdateClose, close));
                }
            }
        }
        let button = lens(frame);
        if let Some(action) = self.actions.shortcut() {
            controls.push((action.into(), super::shortcut_rect(button)));
        }
        controls.push((Lens, button));
        for (i, c) in self.chips.iter().enumerate() {
            let mut r = c.bounds;
            let remove = c.filter.is_some() && c.filter != Some(Filter::All);
            if remove {
                r.size.x -= 32.;
            }
            controls.push((Chip(i), r));
            if remove {
                controls.push((Remove(i), rect(r.pos + dvec2(r.size.x, 0.), 32., r.size.y)));
            }
        }
        for &(r, action) in &self.empty {
            controls.push((Empty(action), r));
        }
        controls
    }

    pub(in crate::app) fn pointer(&mut self, touch: bool) {
        self.touch = touch;
        self.focus = None;
    }

    pub(in crate::app) fn input_focused(&mut self) {
        if self.filters {
            self.focus = Some(Input);
        }
    }

    pub(in crate::app) fn open_input(&self) -> bool {
        !self.touch
    }

    pub(in crate::app) fn close_overlay(&mut self, keyboard: bool) {
        if self.filters || self.drawer {
            self.focus = keyboard.then_some(if self.filters { Lens } else { Menu });
        }
        self.drawer = false;
        self.filters = false;
    }
}

impl Panel {
    pub(super) fn grabber(&self) -> Rect {
        if self.wide {
            rect(self.bounds.pos + dvec2(1., 1.), 1., 1.)
        } else {
            rect(self.bounds.pos, self.bounds.size.x, 20.)
        }
    }
}

fn next(
    controls: &[(Target, Rect)],
    tiles: usize,
    current: Option<Target>,
    reverse: bool,
) -> Target {
    use super::super::setup_hint::Tip;
    let before_tiles = controls
        .iter()
        .position(|(target, _)| {
            matches!(target, SetupHint(action) if action.tip == Tip::Sources) || *target == More
        })
        .unwrap_or(controls.len());
    let after_tiles = before_tiles + tiles;
    let n = controls.len() + tiles;
    let index = current.and_then(|target| match target {
        Tile(i) if i < tiles => Some(before_tiles + i),
        _ => controls
            .iter()
            .position(|(item, _)| *item == target)
            .map(|index| {
                if index >= before_tiles {
                    index + tiles
                } else {
                    index
                }
            }),
    });
    let i = if reverse {
        (index.unwrap_or(0) + n - 1) % n
    } else {
        index.map_or(0, |i| (i + 1) % n)
    };
    if i < before_tiles {
        controls[i].0
    } else if i < after_tiles {
        Tile(i - before_tiles)
    } else {
        controls[i - tiles].0
    }
}

fn tile_stop(target: Target) -> Option<(usize, usize)> {
    match target {
        Tile(index) => Some((index, 0)),
        TilePlay(index) => Some((index, 1)),
        TileSeek(index) => Some((index, 2)),
        TileStar(index) => Some((index, 3)),
        _ => None,
    }
}

fn next_with_tile_controls(
    controls: &[(Target, Rect)],
    tiles: usize,
    current: Option<Target>,
    reverse: bool,
    enabled: impl Fn(usize) -> [bool; 3],
    laid_out: impl Fn(usize) -> bool,
) -> Target {
    let stops = |index| {
        let [play, seek, star] = enabled(index);
        [
            Some(Tile(index)),
            play.then_some(TilePlay(index)),
            seek.then_some(TileSeek(index)),
            star.then_some(TileStar(index)),
        ]
    };
    if let Some((index, slot)) = current
        .and_then(tile_stop)
        .filter(|(index, _)| *index < tiles && laid_out(*index))
    {
        let stops = stops(index);
        let next = if reverse {
            stops[..slot].iter().rev().flatten().next()
        } else {
            stops[slot + 1..].iter().flatten().next()
        };
        if let Some(target) = next {
            return *target;
        }
    }
    let mut current =
        current.map(|target| tile_stop(target).map_or(target, |(index, _)| Tile(index)));
    let first = loop {
        let target = next(controls, tiles, current, reverse);
        if matches!(target, Tile(index) if !laid_out(index)) {
            current = Some(target);
        } else {
            break target;
        }
    };
    match first {
        Tile(index) if reverse => stops(index)
            .into_iter()
            .flatten()
            .next_back()
            .unwrap_or(Tile(index)),
        target => target,
    }
}

impl Gallery {
    fn library_tile_controls(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        let visible = self.main_page()
            && !self.settings.open
            && !self.settings.update.notes_open()
            && !self.chrome.showing_search()
            && !self.chrome.drawer
            && !self.chrome.add
            && self.page_mode != crate::library::PageMode::Imported;
        let mut viewport = self.viewport;
        if self.chrome.covers_header(viewport.pos) {
            viewport.size.y = (viewport.pos.y + viewport.size.y - self.chrome.header_end).max(0.);
            viewport.pos.y = self.chrome.header_end;
        }
        visible
            .then(|| self.visible_grid_tiles())
            .into_iter()
            .flatten()
            .filter_map(move |tile| {
                self.files.get(tile.index)?;
                super::empty::visible_bounds(self.grid_tile_bounds(tile), viewport)
                    .map(|bounds| (tile.index, bounds))
            })
    }

    pub(in crate::app) fn library_tile_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, RangeValue, Role, States},
        };

        let mut tiles: Vec<_> = self.library_tile_controls().collect();
        tiles.sort_unstable_by_key(|&(index, _)| index);
        let now = chrono::Utc::now();
        let stars: std::collections::HashMap<_, _> = self.library_star_controls().collect();
        for (index, bounds) in tiles {
            let file = &self.files[index];
            let mut states = States::FOCUSABLE;
            if self.selection.ids.contains(&file.id) {
                states = states | States::SELECTED;
            }
            if self.chrome.focus == Some(Tile(index)) {
                states = states | States::FOCUSED;
            }
            let mut name = tile_label(file, self.stars_enabled);
            name.push_str(", sources ");
            name.push_str(&self.library_source_names(index).join(", "));
            out.push((
                tile_key(&file.id),
                None,
                Node {
                    role: Role::Button,
                    name,
                    bounds: a11y::semantic_rect(bounds),
                    states,
                    actions: Actions::PRESS,
                    ..Default::default()
                },
            ));
            if let Some((play, active, playing)) = self
                .library_video
                .play_control(&file.id)
                .filter(|_| self.inline_video_input())
            {
                if let Some(play) = super::empty::visible_bounds(play, bounds) {
                    let name = match (active, playing) {
                        (true, true) => "Pause".into(),
                        (true, false) => "Play".into(),
                        (false, _) => format!("Play video {}", file.path),
                    };
                    out.push((
                        tile_play_key(&file.id),
                        None,
                        Node {
                            role: Role::Button,
                            name,
                            bounds: a11y::semantic_rect(play),
                            states: self.tile_focus_state(TilePlay(index)),
                            actions: Actions::PRESS,
                            ..Default::default()
                        },
                    ));
                }
            }
            if let Some((seek, position, duration)) = self
                .library_video
                .seek_control(&file.id)
                .filter(|_| self.inline_video_input())
            {
                if let Some(seek) = super::empty::visible_bounds(seek, bounds) {
                    out.push((
                        tile_seek_key(&file.id),
                        None,
                        Node {
                            role: Role::Slider,
                            name: "Seek".into(),
                            bounds: a11y::semantic_rect(seek),
                            states: self.tile_focus_state(TileSeek(index)),
                            actions: Actions::SET_VALUE | Actions::INCREMENT | Actions::DECREMENT,
                            range: Some(RangeValue {
                                min: 0.,
                                max: duration as f64 / 1000.,
                                now: (position.min(duration) / 250 * 250) as f64 / 1000.,
                                step: 0.,
                            }),
                            ..Default::default()
                        },
                    ));
                }
            }
            if let Some(bounds) = stars
                .get(&index)
                .and_then(|&star| super::empty::visible_bounds(star, bounds))
            {
                let ready = self.can_give_library_star(index, now);
                let mut states = if ready {
                    States::FOCUSABLE
                } else {
                    States::DISABLED
                };
                if self.chrome.focus == Some(TileStar(index)) {
                    states = states | States::FOCUSED;
                }
                out.push((
                    tile_star_key(&file.id),
                    None,
                    Node {
                        role: Role::Button,
                        name: self.library_star_label(index, now).into(),
                        bounds: a11y::semantic_rect(bounds),
                        states,
                        actions: if ready {
                            Actions::PRESS
                        } else {
                            Actions::empty()
                        },
                        ..Default::default()
                    },
                ));
            }
        }
    }

    fn tile_focus_state(&self, target: Target) -> makepad_platform::a11y_tree::States {
        use makepad_platform::a11y_tree::States;
        if self.chrome.focus == Some(target) {
            States::FOCUSABLE | States::FOCUSED
        } else {
            States::FOCUSABLE
        }
    }

    pub(in crate::app) fn library_tile_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return ActionResult::Unhandled;
        };
        let now = chrono::Utc::now();
        let target = self.library_tile_controls().find_map(|(index, tile)| {
            let id = &self.files[index].id;
            if tile_key(id) == key && request.action == Actions::PRESS {
                Some(Tile(index))
            } else if tile_star_key(id) == key
                && request.action == Actions::PRESS
                && self.can_give_library_star(index, now)
                && self.library_star_controls().any(|(i, bounds)| {
                    i == index && super::empty::visible_bounds(bounds, tile).is_some()
                })
            {
                Some(TileStar(index))
            } else if tile_play_key(id) == key
                && request.action == Actions::PRESS
                && self.inline_video_input()
                && self
                    .library_video
                    .play_control(id)
                    .is_some_and(|(bounds, _, _)| {
                        super::empty::visible_bounds(bounds, tile).is_some()
                    })
            {
                Some(TilePlay(index))
            } else if tile_seek_key(id) == key
                && self.inline_video_input()
                && self
                    .library_video
                    .seek_control(id)
                    .is_some_and(|(bounds, _, _)| {
                        super::empty::visible_bounds(bounds, tile).is_some()
                    })
            {
                Some(TileSeek(index))
            } else {
                None
            }
        });
        match target {
            Some(Tile(index)) => self.activate_library_tile(cx, index, false),
            Some(TileStar(index)) => self.give_library_star(cx, index),
            Some(TilePlay(index)) if self.activate_tile_play(cx, index) => {}
            Some(TileSeek(index)) => {
                let id = self.files[index].id.clone();
                if !self.library_video.seek_action(cx, &id, request) {
                    return ActionResult::Unhandled;
                }
            }
            _ => return ActionResult::Unhandled,
        };
        self.area.redraw(cx);
        ActionResult::Handled
    }

    fn activate_tile_play(&mut self, cx: &mut Cx, index: usize) -> bool {
        let Some((bounds, _, _)) = self
            .files
            .get(index)
            .and_then(|file| self.library_video.play_control(&file.id))
        else {
            return false;
        };
        let center = bounds.pos + bounds.size * 0.5;
        self.tap_inline_video(cx, center, center)
    }

    fn library_controls(&self, frame: Rect) -> Vec<(Target, Rect)> {
        let mut controls = self.chrome.controls(
            frame,
            active(&self.query, self.offline) > 0,
            self.stars_enabled,
            self.offline,
        );
        if let Some(bounds) = self.retry_notice_bounds() {
            controls.push((RetryNotice, bounds));
        }
        if let Some(bounds) = self
            .chrome
            .more
            .filter(|_| self.main_page() && !self.chrome.drawer && !self.chrome.filters)
        {
            controls.push((More, bounds));
        }
        for (bounds, action) in self.setup_tip_actions() {
            if action.tip == super::super::setup_hint::Tip::Extra {
                let index = controls
                    .iter()
                    .position(|(target, _)| *target == Nav(4))
                    .unwrap_or(controls.len());
                controls.insert(index, (SetupHint(*action), *bounds));
            } else {
                controls.push((SetupHint(*action), *bounds));
            }
        }
        controls
    }

    fn focus_bounds(&self, target: Target, controls: &[(Target, Rect)]) -> Option<Rect> {
        if let TileStar(index) = target {
            if let Some(bounds) = self
                .library_star_controls()
                .find_map(|(i, bounds)| (i == index).then_some(bounds))
            {
                return Some(bounds);
            }
        }
        if let Some((index, _)) = tile_stop(target) {
            let id = self.files.get(index)?.id.as_str();
            let bounds = match target {
                TilePlay(_) => self
                    .library_video
                    .play_control(id)
                    .map(|(bounds, _, _)| bounds),
                TileSeek(_) => self
                    .library_video
                    .seek_control(id)
                    .map(|(bounds, _, _)| bounds),
                _ => None,
            };
            if bounds.is_some() {
                return bounds;
            }
            let tile = self.grid.as_ref()?.tile(index)?;
            return Some(self.grid_tile_bounds(tile));
        }
        controls.iter().find(|(t, _)| *t == target).map(|(_, r)| *r)
    }

    pub(in crate::app) fn chrome_key(
        &mut self,
        cx: &mut Cx,
        e: &KeyEvent,
        input: &TextInputRef,
    ) -> bool {
        if self.trash.open
            && !self.trash.busy()
            && !self.settings.open
            && !e.modifiers.control
            && !e.modifiers.logo
            && !e.modifiers.alt
        {
            return self.trash_key(cx, e);
        }
        if !self.main_page()
            || self.settings.open
            || self.trash.busy()
            || e.modifiers.control
            || e.modifiers.logo
            || e.modifiers.alt
        {
            return false;
        }
        if !self.selection.ids.is_empty() && !self.chrome.drawer && !self.chrome.filters {
            let handled = self.selection.bar.key(cx, e);
            if handled {
                self.area.redraw(cx)
            }
            return handled;
        }
        if let Some(TileSeek(index)) = self.chrome.focus {
            if let Some(file) = self.files.get(index) {
                if self.library_video.seek_key(cx, &file.id, e.key_code) {
                    self.area.redraw(cx);
                    return true;
                }
            }
        }
        if !matches!(
            e.key_code,
            KeyCode::Tab | KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
        ) {
            return false;
        }
        let frame = self.area.rect(cx);
        let controls = self.library_controls(frame);
        if e.key_code == KeyCode::Tab {
            let tiles = if self.chrome.filters || self.chrome.drawer {
                0
            } else {
                self.files.len()
            };
            let now = chrono::Utc::now();
            let target = next_with_tile_controls(
                &controls,
                tiles,
                self.chrome.focus,
                e.modifiers.shift,
                |index| {
                    let Some(file) = self.files.get(index) else {
                        return [false; 3];
                    };
                    let Some(tile) = self.grid.as_ref().and_then(|grid| grid.tile(index)) else {
                        return [false; 3];
                    };
                    let play = file.media_type.as_deref() == Some("VIDEO")
                        && file.thumb_path.is_some()
                        && tile.height >= 40.
                        && tile.width >= 40.;
                    let seek = self.library_video.seek_control(&file.id).is_some();
                    let star = self.can_give_library_star(index, now)
                        && tile.height >= 28.
                        && tile.width >= 60.;
                    [play, seek, star]
                },
                |index| {
                    self.grid
                        .as_ref()
                        .is_none_or(|grid| grid.tile(index).is_some())
                },
            );
            self.chrome.focus = Some(target);
            self.chrome.touch = false;
            if target == Input {
                input.take_key_focus(cx);
            } else {
                self.completion.dismiss(cx, false);
                cx.set_key_focus(self.area);
            }
            if tile_stop(target).is_some()
                || matches!(target, Chip(_) | Remove(_) | Empty(_) | More)
            {
                if let Some(r) = self.focus_bounds(target, &controls) {
                    let top = frame.pos.y + 52.;
                    let bottom = frame.pos.y + frame.size.y;
                    if r.pos.y < top || r.size.y > bottom - top {
                        self.scroll += r.pos.y - top;
                    } else if r.pos.y + r.size.y > bottom {
                        self.scroll += r.pos.y + r.size.y - bottom;
                    }
                }
            } else if target == Menu && self.chrome.hidden {
                self.chrome.hidden = false;
            }
        } else {
            let Some(target) = self.chrome.focus else {
                return false;
            };
            if target == Input {
                return false;
            }
            if e.is_repeat {
                return true;
            }
            if let Tile(i) = target {
                self.activate_library_tile(cx, i, false);
            } else if let TilePlay(i) = target {
                self.activate_tile_play(cx, i);
            } else if matches!(target, TileSeek(_)) {
                return false;
            } else if let TileStar(i) = target {
                self.give_library_star(cx, i);
                self.chrome.focus = Some(Tile(i));
            } else if let SetupHint(action) = target {
                self.chrome.focus = None;
                self.activate_setup_hint(cx, action);
            } else if target == RetryNotice {
                self.chrome.focus = None;
                self.activate_notice_retry(cx);
            } else if target == ClosePanel || target == CloseMenu {
                self.chrome.close_overlay(true);
                self.completion.dismiss(cx, true);
            } else if let Some(r) = self.focus_bounds(target, &controls) {
                let drawer = self.chrome.drawer;
                let filters = self.chrome.filters;
                self.chrome_tap(cx, frame, r.pos + r.size * 0.5);
                if self.chrome.drawer != drawer {
                    self.chrome.focus = Some(if self.chrome.drawer { CloseMenu } else { Menu });
                }
                if self.chrome.filters != filters {
                    self.chrome.focus = Some(if self.chrome.filters { Input } else { Lens });
                }
                if matches!(target, Remove(_) | Reset | Empty(_)) {
                    self.chrome.focus = None;
                }
            }
        }
        self.area.redraw(cx);
        true
    }

    pub(super) fn draw_focus(&mut self, cx: &mut Cx2d, frame: Rect) {
        let Some(target) = self.chrome.focus else {
            return;
        };
        if matches!(target, Input | RetryNotice)
            || (tile_stop(target).is_some() && (self.chrome.filters || self.chrome.drawer))
        {
            return;
        }
        let controls = self.library_controls(frame);
        let Some(mut r) = self.focus_bounds(target, &controls) else {
            return;
        };
        let pad = if matches!(target, ClearSearch | CloseMenu | Chip(_) | Remove(_)) {
            0.
        } else {
            4.
        };
        r.pos -= dvec2(pad, pad);
        r.size += dvec2(pad * 2., pad * 2.);
        let color = self.palette().ring;
        let ring = if matches!(
            target,
            Nav(_)
                | Add
                | Sync
                | Lens
                | Folder
                | Empty(_)
                | More
                | TilePlay(_)
                | TileSeek(_)
                | TileStar(_)
        ) {
            &mut self.focus_pill
        } else {
            &mut self.focus_box
        };
        let old = ring.color;
        ring.color = Vec4f::from_u32(color);
        ring.draw_abs(cx, r);
        ring.color = old;
    }

    pub(in crate::app) fn pointer_opened(&mut self, was_drawer: bool, was_filters: bool) {
        if self.chrome.drawer && !was_drawer {
            self.chrome.focus = Some(CloseMenu);
        }
        if self.chrome.filters && !was_filters && !self.chrome.touch {
            self.chrome.focus = Some(Input);
        }
    }
}

impl From<super::LibraryAction> for Target {
    fn from(value: super::LibraryAction) -> Self {
        match value {
            super::LibraryAction::Add => Add,
            super::LibraryAction::Sync => Sync,
            super::LibraryAction::Folder => Folder,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_controls_tab_order_skips_disabled_controls_in_both_directions() {
        let controls = [(Lens, Rect::default())];
        let enabled = |index| {
            if index == 0 {
                [true, true, true]
            } else {
                [false; 3]
            }
        };
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(Tile(0)), false, enabled, |_| true),
            TilePlay(0)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(TilePlay(0)), false, enabled, |_| true),
            TileSeek(0)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(TileSeek(0)), false, enabled, |_| true),
            TileStar(0)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(TileStar(0)), false, enabled, |_| true),
            Tile(1)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(Tile(1)), false, enabled, |_| true),
            Lens
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(Lens), true, enabled, |_| true),
            Tile(1)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(Tile(1)), true, enabled, |_| true),
            TileStar(0)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(TileStar(0)), true, enabled, |_| true),
            TileSeek(0)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 2, Some(TilePlay(0)), true, enabled, |_| true),
            Tile(0)
        );
    }

    #[test]
    fn tab_skips_copy_indices_hidden_by_a_library_stack() {
        let controls = [(Lens, Rect::default())];
        let visible = |index| index != 1;
        let enabled = |_| [false; 3];
        assert_eq!(
            next_with_tile_controls(&controls, 3, Some(Tile(0)), false, enabled, visible),
            Tile(2)
        );
        assert_eq!(
            next_with_tile_controls(&controls, 3, Some(Tile(2)), true, enabled, visible),
            Tile(0)
        );
    }

    #[test]
    fn library_tile_labels_keep_the_visual_file_metadata() {
        let make_file = |id, stars| -> crate::library::File {
            serde_json::from_value(serde_json::json!({
                "id": id, "sha256": "same-content", "path": "clip.mp4",
                "mediaType": "VIDEO", "locationType": "REMOTE", "stars": stars,
                "hasRelations": true
            }))
            .unwrap()
        };
        let first = make_file("copy-a", 1);
        let second = make_file("copy-b", 3);
        assert_eq!(
            tile_label(&first, true),
            "Open clip.mp4 (video), 1 star, has related posts, not on this device"
        );
        assert_eq!(
            tile_label(&second, true),
            "Open clip.mp4 (video), 3 stars, has related posts, not on this device"
        );
        assert_eq!(
            tile_label(&first, false),
            "Open clip.mp4 (video), has related posts, not on this device"
        );
        assert_ne!(tile_key(&first.id), tile_key(&second.id));
    }
    #[test]
    fn load_more_is_reached_after_the_last_tile() {
        let controls = [(Lens, Rect::default()), (More, Rect::default())];
        assert_eq!(next(&controls, 2, Some(Lens), false), Tile(0));
        assert_eq!(next(&controls, 2, Some(Tile(1)), false), More);
        assert_eq!(next(&controls, 2, Some(More), false), Lens);
    }

    #[test]
    fn library_connection_and_import_have_separate_tab_stops() {
        use super::super::empty::Action;
        let mut chrome = Chrome::default();
        for action in [Action::Connect, Action::Add] {
            chrome.empty.push((Rect::default(), action));
        }
        let controls = chrome.controls(rect(dvec2(0., 0.), 390., 844.), false, false, false);
        assert_eq!(
            next(&controls, 0, Some(Empty(Action::Connect)), false),
            Empty(Action::Add)
        );
        assert_eq!(
            next(&controls, 0, Some(Empty(Action::Add)), true),
            Empty(Action::Connect)
        );
    }

    #[test]
    fn panel_tabs_wrap_and_skip_absent_controls() {
        let c = Chrome {
            filters: true,
            ..Default::default()
        };
        let frame = rect(dvec2(0., 0.), 390., 844.);
        let controls = c.controls(frame, false, false, false);
        let offline = c.controls(frame, false, false, true);
        assert!(controls.iter().any(|(target, _)| *target == Media(2)));
        assert!(!offline.iter().any(|(target, _)| *target == Media(2)));
        assert_eq!(next(&controls, 0, Some(Input), false), ClosePanel);
        assert_eq!(next(&controls, 0, Some(Input), true), Order(2));
        assert_eq!(next(&controls, 0, Some(ClosePanel), true), Input);
        assert!(!controls
            .iter()
            .any(|(t, _)| matches!(t, Reset | Order(3) | Lens)));
        let c = Chrome {
            has_text: true,
            ..c
        };
        let extra = c.controls(frame, true, true, false);
        assert_eq!(next(&extra, 0, Some(Input), false), ClearSearch);
        assert_eq!(next(&extra, 0, Some(ClearSearch), false), ClosePanel);
        for w in [390., 1024.] {
            let panel = Panel::new(rect(dvec2(0., 0.), w, 768.), Default::default());
            assert!(!panel.editor(true).contains(panel.clear().pos));
            assert_eq!(panel.editor(false), panel.input);
        }
        assert_eq!(next(&extra, 0, Some(Input), true), Order(3));
        assert_eq!(next(&extra, 0, Some(ClosePanel), false), Reset);
    }
    #[test]
    fn drawer_confines_focus_and_escape_restores_trigger() {
        let mut c = Chrome {
            drawer: true,
            ..Default::default()
        };
        let controls = c.controls(rect(dvec2(0., 0.), 390., 844.), false, false, false);
        assert_eq!(next(&controls, 0, Some(CloseMenu), false), Nav(0));
        assert_eq!(next(&controls, 0, Some(Nav(0)), true), CloseMenu);
        c.close_overlay(true);
        assert_eq!(c.focus, Some(Menu));
        c.filters = true;
        c.close_overlay(true);
        assert_eq!(c.focus, Some(Lens));
        c.pointer(true);
        assert!(!c.open_input());
        assert_eq!(c.focus, None);
    }
    #[test]
    fn grid_tab_order_does_not_depend_on_the_number_of_visible_rows() {
        let c = Chrome::default();
        let controls = c.controls(rect(dvec2(0., 0.), 1024., 768.), false, false, false);
        assert_eq!(next(&controls, 5000, None, false), Nav(0));
        assert_eq!(next(&controls, 5000, Some(Nav(4)), false), Add);
        assert_eq!(next(&controls, 5000, Some(Lens), false), Tile(0));
        assert_eq!(next(&controls, 5000, Some(Tile(0)), true), Lens);
        assert_eq!(next(&controls, 5000, Some(Tile(4999)), false), Nav(0));

        let mut controls = controls;
        let sources = SetupHint(super::super::super::setup_hint::Action {
            tip: super::super::super::setup_hint::Tip::Sources,
            open: true,
        });
        controls.push((sources, Rect::default()));
        assert_eq!(next(&controls, 5000, Some(Tile(4999)), false), sources);
        assert_eq!(next(&controls, 5000, Some(sources), false), Nav(0));
        assert_eq!(next(&controls, 5000, Some(sources), true), Tile(4999));
    }
}

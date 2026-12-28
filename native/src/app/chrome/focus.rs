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
    Tile(usize),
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
}

use Target::*;

impl Chrome {
    fn controls(&self, frame: Rect, reset: bool, stars: bool) -> Vec<(Target, Rect)> {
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
    let n = controls.len() + tiles;
    let index = current.and_then(|target| match target {
        Tile(i) if i < tiles => Some(controls.len() + i),
        _ => controls.iter().position(|(t, _)| *t == target),
    });
    let i = if reverse {
        (index.unwrap_or(0) + n - 1) % n
    } else {
        index.map_or(0, |i| (i + 1) % n)
    };
    if i < controls.len() {
        controls[i].0
    } else {
        Tile(i - controls.len())
    }
}

impl Gallery {
    fn focus_bounds(&self, target: Target, controls: &[(Target, Rect)]) -> Option<Rect> {
        if let Tile(index) = target {
            let tile = self.grid.as_ref()?.tile(index)?;
            return Some(rect(
                self.viewport.pos + dvec2(tile.x, tile.y - self.grid_scroll),
                tile.width,
                tile.height,
            ));
        }
        controls.iter().find(|(t, _)| *t == target).map(|(_, r)| *r)
    }

    pub(in crate::app) fn chrome_key(
        &mut self,
        cx: &mut Cx,
        e: &KeyEvent,
        input: &TextInputRef,
    ) -> bool {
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
        if !matches!(
            e.key_code,
            KeyCode::Tab | KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
        ) {
            return false;
        }
        let frame = self.area.rect(cx);
        let controls = self
            .chrome
            .controls(frame, active(&self.query) > 0, self.stars_enabled);
        if e.key_code == KeyCode::Tab {
            let tiles = if self.chrome.filters || self.chrome.drawer {
                0
            } else {
                self.files.len()
            };
            let target = next(&controls, tiles, self.chrome.focus, e.modifiers.shift);
            self.chrome.focus = Some(target);
            self.chrome.touch = false;
            if target == Input {
                input.take_key_focus(cx);
            } else {
                self.completion.dismiss(cx, false);
                cx.set_key_focus(self.area);
            }
            if matches!(target, Tile(_) | Chip(_) | Remove(_) | Empty(_)) {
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
                if i < self.files.len() {
                    self.open(cx, i);
                }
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
        if target == Input
            || (matches!(target, Tile(_)) && (self.chrome.filters || self.chrome.drawer))
        {
            return;
        }
        let controls = self
            .chrome
            .controls(frame, active(&self.query) > 0, self.stars_enabled);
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
        let ring = if matches!(target, Nav(_) | Add | Sync | Lens | Folder | Empty(_)) {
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
    fn library_connection_and_import_have_separate_tab_stops() {
        use super::super::empty::Action;
        let mut chrome = Chrome::default();
        for action in [Action::Connect, Action::Add] {
            chrome.empty.push((Rect::default(), action));
        }
        let controls = chrome.controls(rect(dvec2(0., 0.), 390., 844.), false, false);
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
        let controls = c.controls(frame, false, false);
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
        let extra = c.controls(frame, true, true);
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
        let controls = c.controls(rect(dvec2(0., 0.), 390., 844.), false, false);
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
        let controls = c.controls(rect(dvec2(0., 0.), 1024., 768.), false, false);
        assert_eq!(next(&controls, 5000, None, false), Nav(0));
        assert_eq!(next(&controls, 5000, Some(Nav(4)), false), Add);
        assert_eq!(next(&controls, 5000, Some(Lens), false), Tile(0));
        assert_eq!(next(&controls, 5000, Some(Tile(0)), true), Lens);
        assert_eq!(next(&controls, 5000, Some(Tile(4999)), false), Nav(0));
    }
}

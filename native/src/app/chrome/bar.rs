use super::{glyph, rect, Gallery, WIDE};
use makepad_widgets::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum Choice {
    Star,
    Add,
    Remove,
    Delete,
    HistoryRemove,
    All,
    Cancel,
    More,
    Favorite,
    Unfavorite,
    VoteUp,
    VoteDown,
}
use Choice::*;

impl Choice {
    fn key(self) -> u64 {
        live_id!(selection_bar_action).0.wrapping_add(self as u64)
    }

    fn label(self) -> &'static str {
        match self {
            Star => "Give a star",
            Add => "Add tag",
            Remove => "Remove tag",
            Delete => "Delete",
            HistoryRemove => "Remove from History",
            All => "Select all",
            Cancel => "Cancel",
            More => "Actions",
            Favorite => "Favorite",
            Unfavorite => "Unfavorite",
            VoteUp => "Vote up",
            VoteDown => "Vote down",
        }
    }

    pub(in crate::app) fn clicked(self, actions: &Actions) -> bool {
        actions
            .iter()
            .any(|a| a.downcast_ref::<Self>() == Some(&self))
    }
}

#[derive(Default)]
pub(in crate::app) struct Bar {
    bounds: Option<Rect>,
    buttons: Vec<(Choice, Rect)>,
    pub(in crate::app) open: bool,
    focus: Option<Choice>,
}

impl Bar {
    fn controls(&self) -> impl Iterator<Item = (Choice, Rect)> + '_ {
        let more = self.open.then(|| {
            let bounds = self.bounds.unwrap();
            (
                More,
                rect(bounds.pos + dvec2(bounds.size.x - 105., 9.), 44., 44.),
            )
        });
        self.buttons.iter().copied().chain(more)
    }

    fn layout(&mut self, frame: Rect, count: f64, choices: &[(Choice, f64)], menu_width: f64) {
        let wide = frame.size.x >= WIDE;
        let edge = if wide { 24. } else { 20. };
        let available = frame.size.x - edge * 2. - if wide { 248. } else { 0. };
        let base = 16. + count + 8. + 9.;
        let full = base + choices.iter().map(|(_, width)| width + 8.).sum::<f64>();
        let folded = full > available;
        let width = if folded { base + 2. * 52. } else { full };
        let pos = frame.pos + frame.size - dvec2(width + edge, 62. + edge);
        self.bounds = Some(rect(pos, width, 62.));
        self.buttons.clear();
        if folded {
            let more = pos + dvec2(width - 105., 9.);
            if self.open {
                let rows = choices.len() - 1;
                let origin = more + dvec2(44. - menu_width, -12. - (rows as f64 * 50. + 12.));
                for (i, (choice, _)) in choices[..rows].iter().enumerate() {
                    self.buttons.push((
                        *choice,
                        rect(
                            origin + dvec2(7., 7. + i as f64 * 50.),
                            menu_width - 14.,
                            48.,
                        ),
                    ));
                }
            } else {
                self.buttons.push((More, rect(more, 44., 44.)));
            }
            self.buttons
                .push((Cancel, rect(more + dvec2(52., 0.), 44., 44.)));
        } else {
            self.open = false;
            let mut cursor = pos + dvec2(base - 1., 9.);
            for &(choice, w) in choices {
                self.buttons.push((choice, rect(cursor, w, 44.)));
                cursor.x += w + 8.;
            }
        }
        if !self.buttons.iter().any(|(c, _)| Some(*c) == self.focus) {
            self.focus = None
        }
    }

    pub(in crate::app) fn blocks(&self, point: Vec2d) -> bool {
        self.open || self.bounds.is_some_and(|r| r.contains(point))
    }

    fn activate(&mut self, cx: &mut Cx, choice: Option<Choice>) {
        self.open = choice == Some(More);
        if let Some(action) = choice.filter(|a| *a != More) {
            cx.action(action)
        }
    }

    pub(in crate::app) fn tap(&mut self, cx: &mut Cx, abs: Vec2d) -> bool {
        if !self.blocks(abs) {
            return false;
        }
        self.focus = None;
        let choice = self
            .buttons
            .iter()
            .find(|(_, r)| r.contains(abs))
            .map(|(c, _)| *c);
        self.activate(cx, choice);
        true
    }

    pub(in crate::app) fn key(&mut self, cx: &mut Cx, e: &KeyEvent) -> bool {
        if self.buttons.is_empty() {
            return false;
        }
        match e.key_code {
            KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp => {
                let reverse = e.modifiers.shift || e.key_code == KeyCode::ArrowUp;
                let index = self
                    .buttons
                    .iter()
                    .position(|(c, _)| Some(*c) == self.focus);
                let len = self.buttons.len();
                let next = if reverse {
                    (index.unwrap_or(0) + len - 1) % len
                } else {
                    index.map_or(0, |i| (i + 1) % len)
                };
                self.focus = Some(self.buttons[next].0);
            }
            KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space if self.focus.is_some() => {
                if !e.is_repeat {
                    self.activate(cx, self.focus)
                }
            }
            _ => return false,
        }
        true
    }
}

impl Gallery {
    fn active_selection_bar(&self) -> Option<&Bar> {
        if self.chrome.drawer || self.chrome.filters {
            return None;
        }
        if self.explore.open {
            return (self.explore.selection.active()
                && !self.explore.selection.confirming()
                && !self.explore.editing)
                .then_some(&self.explore.selection.selection.bar);
        }
        (!self.selection.ids.is_empty() && !self.bulk.running).then_some(&self.selection.bar)
    }

    pub(in crate::app) fn selection_bar_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        if let Some(bar) = self.active_selection_bar() {
            for (choice, bounds) in bar.controls() {
                out.push((
                    choice.key(),
                    None,
                    Node {
                        role: Role::Button,
                        name: choice.label().into(),
                        bounds: a11y::semantic_rect(bounds),
                        states: States::FOCUSABLE,
                        actions: Actions::PRESS,
                        ..Default::default()
                    },
                ));
            }
        }
    }

    pub(in crate::app) fn selection_bar_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if request.action != Actions::PRESS {
            return ActionResult::Unhandled;
        }
        let key = cx.a11y.action_part_key(request.node);
        let choice = self.active_selection_bar().and_then(|bar| {
            bar.controls()
                .find_map(|(choice, _)| (Some(choice.key()) == key).then_some(choice))
        });
        let Some(choice) = choice else {
            return ActionResult::Unhandled;
        };
        let bar = if self.explore.open {
            &mut self.explore.selection.selection.bar
        } else {
            &mut self.selection.bar
        };
        if choice == More && bar.open {
            bar.activate(cx, None);
        } else {
            bar.activate(cx, Some(choice));
        }
        self.area.redraw(cx);
        ActionResult::Handled
    }

    pub(super) fn draw_selection_bar(&mut self, cx: &mut Cx2d, frame: Rect) {
        if self.selection.ids.is_empty()
            || self.bulk.running
            || self.chrome.drawer
            || self.chrome.filters
        {
            self.selection.bar = Bar::default();
            return;
        }
        let choices: Vec<_> = [Star, Add, Remove, Delete, All, Cancel]
            .into_iter()
            .filter(|&c| {
                (c != Star || self.stars_enabled) && (c != Delete || self.trash.enabled.is_some())
            })
            .collect();
        let mut bar = std::mem::take(&mut self.selection.bar);
        self.draw_action_bar(cx, frame, &mut bar, self.selection.ids.len(), &choices);
        self.selection.bar = bar;
    }

    pub(in crate::app) fn draw_action_bar(
        &mut self,
        cx: &mut Cx2d,
        frame: Rect,
        bar: &mut Bar,
        count: usize,
        actions: &[Choice],
    ) {
        let count = format!("{count} selected");
        let measure = |cx: &mut Cx2d, font: &mut DrawText, s: &str| {
            font.layout(cx, 0., 0., None, false, Align::default(), s)
                .size_in_lpxs
                .width as f64
        };
        let count_width = measure(cx, &mut self.nav_text, &count);
        let mut choices = Vec::new();
        let mut menu_width: f64 = 0.;
        for &c in actions {
            choices.push((c, 56. + measure(cx, &mut self.bar_text, c.label())));
            menu_width = menu_width.max(70. + measure(cx, &mut self.menu_text, c.label()));
        }
        bar.layout(frame, count_width, &choices, menu_width);
        let bounds = bar.bounds.unwrap();
        let colors = self.palette();
        let previous = (
            self.menu_surface.color,
            self.active_more.color,
            self.focus_pill.color,
            self.nav_text.color,
            self.bar_text.color,
            self.menu_text.color,
        );
        self.menu_surface.color = Vec4f::from_u32(colors.popover);
        self.active_more.color = Vec4f::from_u32(colors.muted);
        self.focus_pill.color = Vec4f::from_u32(colors.ring);
        self.capsule.color = Vec4f::from_u32(colors.section);
        self.capsule.draw_abs(cx, bounds);
        self.nav_text.color = Vec4f::from_u32(colors.foreground);
        self.nav_text
            .draw_abs(cx, bounds.pos + dvec2(20., 20.), &count);
        let more = rect(bounds.pos + dvec2(bounds.size.x - 105., 9.), 44., 44.);
        if bar.open {
            let origin = bar.buttons[0].1.pos - dvec2(7., 7.);
            self.menu_surface
                .draw_abs(cx, rect(origin, menu_width, more.pos.y - origin.y - 12.));
        }
        for &(c, r) in bar.buttons.iter().chain(bar.open.then_some(&(More, more))) {
            let in_menu = bar.open && c != More && c != Cancel;
            let fg = if matches!(c, Delete | HistoryRemove | Unfavorite) {
                colors.destructive
            } else {
                colors.foreground
            };
            if !in_menu {
                self.capsule.color = Vec4f::from_u32(if matches!(c, Delete | HistoryRemove | Unfavorite) {
                    colors.destructive & 0xffffff29
                } else {
                    colors.muted
                });
                if bar.open && c == More {
                    self.active_more.draw_abs(cx, r)
                } else {
                    self.capsule.draw_abs(cx, r)
                }
            }
            let icon = match c {
                Star => &mut self.star_icon,
                Add => &mut self.tag_icon,
                Remove => &mut self.tags_icon,
                Delete | HistoryRemove => &mut self.delete_icon,
                All => &mut self.all_icon,
                Cancel => &mut self.close_icon,
                More => &mut self.more_icon,
                Favorite | Unfavorite => &mut self.account_heart_icon,
                VoteUp => &mut self.explore_vote_up_icon,
                VoteDown => &mut self.explore_vote_down_icon,
            };
            if in_menu {
                glyph(cx, icon, r.pos + dvec2(10., 14.), 20., fg);
                self.menu_text.color = Vec4f::from_u32(fg);
                self.menu_text
                    .draw_abs(cx, r.pos + dvec2(44., 13.5), c.label());
            } else if r.size.x == 44. {
                glyph(cx, icon, r.pos + dvec2(14., 14.), 16., fg);
            } else {
                glyph(cx, icon, r.pos + dvec2(17., 14.), 16., fg);
                self.bar_text.color = Vec4f::from_u32(fg);
                self.bar_text
                    .draw_abs(cx, r.pos + dvec2(39., 12.), c.label());
            }
            if bar.focus == Some(c) {
                self.focus_pill.draw_abs(cx, r);
            }
        }
        (
            self.menu_surface.color,
            self.active_more.color,
            self.focus_pill.color,
            self.nav_text.color,
            self.bar_text.color,
            self.menu_text.color,
        ) = previous;
    }

    pub(in crate::app) fn selected_check(&mut self, cx: &mut Cx2d, r: Rect, index: usize) {
        let scale = self.selection.check_scale(&self.files[index].id);
        self.draw_selected_check(cx, r, scale);
    }

    pub(in crate::app) fn draw_selected_check(&mut self, cx: &mut Cx2d, r: Rect, scale: f64) {
        let center = r.pos + r.size * 0.5;
        let square = |size: f64| {
            rect(
                center - dvec2(size, size) * scale * 0.5,
                size * scale,
                size * scale,
            )
        };
        let colors = self.palette();
        self.pill(cx, square(68.), 0x00000040);
        self.pill(cx, square(56.), colors.primary);
        glyph(
            cx,
            &mut self.check_icon,
            square(32.).pos,
            32. * scale,
            colors.primary_foreground,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessible_controls_follow_the_visible_menu_and_keep_distinct_keys() {
        let mut bar = Bar::default();
        let actions = [(HistoryRemove, 188.), (All, 115.), (Cancel, 100.)];
        let frame = rect(dvec2(0., 0.), 390., 844.);
        bar.layout(frame, 78., &actions, 220.);
        assert_eq!(
            bar.controls().map(|(c, _)| c).collect::<Vec<_>>(),
            [More, Cancel]
        );
        bar.open = true;
        bar.layout(frame, 78., &actions, 220.);
        let controls = bar.controls().collect::<Vec<_>>();
        assert_eq!(
            controls.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
            [HistoryRemove, All, Cancel, More]
        );
        let keys: std::collections::HashSet<_> = controls.iter().map(|(c, _)| c.key()).collect();
        assert_eq!(keys.len(), controls.len());
        assert!(controls.iter().all(|(_, r)| r.size.x > 0. && r.size.y > 0.));
        bar.layout(rect(dvec2(0., 0.), 1024., 768.), 78., &actions, 220.);
        assert_eq!(
            bar.controls().map(|(c, _)| c).collect::<Vec<_>>(),
            [HistoryRemove, All, Cancel]
        );
    }

    #[test]
    fn history_menu_keeps_cancel_available_when_actions_are_folded() {
        let mut bar = Bar::default();
        let actions = [(HistoryRemove, 188.), (All, 115.), (Cancel, 100.)];
        let frame = |w| rect(dvec2(0., 0.), w, 844.);
        bar.layout(frame(390.), 78., &actions, 220.);
        assert_eq!(
            bar.buttons.iter().map(|b| b.0).collect::<Vec<_>>(),
            [More, Cancel]
        );
        bar.open = true;
        bar.layout(frame(390.), 78., &actions, 220.);
        assert_eq!(
            bar.buttons.iter().map(|b| b.0).collect::<Vec<_>>(),
            [HistoryRemove, All, Cancel]
        );
        bar.layout(frame(1024.), 78., &actions, 220.);
        assert!(!bar.open);
        assert!(bar.bounds.unwrap().pos.x >= 248. + 24.);
        assert_eq!(bar.buttons[0].0, HistoryRemove);
    }

    #[test]
    fn folding_tracks_the_sidebar_and_available_actions() {
        let mut bar = Bar::default();
        let choices = [
            (Add, 108.),
            (Remove, 136.),
            (Delete, 99.),
            (All, 115.),
            (Cancel, 100.),
        ];
        let frame = |w| rect(dvec2(0., 0.), w, 844.);
        bar.layout(frame(390.), 78., &choices, 155.);
        assert_eq!(bar.buttons[0].0, More);
        bar.open = true;
        bar.layout(frame(390.), 78., &choices, 155.);
        assert_eq!(
            bar.buttons.iter().map(|b| b.0).collect::<Vec<_>>(),
            [Add, Remove, Delete, All, Cancel]
        );
        assert!(bar.buttons[3].1.pos.y + 48. < bar.bounds.unwrap().pos.y);
        bar.layout(frame(1024.), 78., &choices, 155.);
        assert!(!bar.open);
        assert!(bar.bounds.unwrap().pos.x >= 248. + 24.);
        let mut starred = vec![(Star, 130.)];
        starred.extend(choices);
        bar.layout(frame(1024.), 78., &starred, 155.);
        assert_eq!(bar.buttons[0].0, More);
        bar.layout(frame(1200.), 78., &starred, 155.);
        assert_eq!(bar.buttons[0].0, Star);
    }
}

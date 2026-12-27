use super::*;

const CORNER_SIZE: f64 = 62.;
const ROW_HEIGHT: f64 = 48.;
const ROW_GAP: f64 = 2.;
const PADDING: f64 = 7.;
const OFFSET: f64 = 12.;
const ROW_CONTENT_INSETS: f64 = 10. + 20. + 14. + 12.;

pub(super) fn more_bounds(frame: Rect) -> Rect {
    let edge = if frame.size.x >= 1024. { 24. } else { 20. };
    within(
        frame.pos + frame.size - dvec2(edge + CORNER_SIZE, edge + CORNER_SIZE),
        CORNER_SIZE,
        CORNER_SIZE,
    )
}

const VOTE_UP: (Action, &str) = (Action::Vote(1), "Vote up");
const VOTE_DOWN: (Action, &str) = (Action::Vote(-1), "Vote down");
const SHARE: (Action, &str) = (Action::ShareLink, "Share");

pub(super) struct Layout {
    panel: Rect,
    rows: Vec<(Rect, Action, &'static str)>,
    can_vote: bool,
}

impl Layout {
    fn new(more: Rect, width: f64, supports_vote: bool, can_vote: bool) -> Self {
        let options: &[_] = if supports_vote {
            &[VOTE_UP, VOTE_DOWN, SHARE]
        } else {
            &[SHARE]
        };
        let row_count = options.len() as f64;
        let height = 2. * PADDING + ROW_HEIGHT * row_count + ROW_GAP * (row_count - 1.);
        let panel = within(
            more.pos + dvec2(more.size.x - width, -OFFSET - height),
            width,
            height,
        );
        let rows = options
            .iter()
            .enumerate()
            .map(|(index, (action, label))| {
                let y = PADDING + (ROW_HEIGHT + ROW_GAP) * index as f64;
                let bounds = within(
                    panel.pos + dvec2(PADDING, y),
                    width - 2. * PADDING,
                    ROW_HEIGHT,
                );
                (bounds, *action, *label)
            })
            .collect();
        Self {
            panel,
            rows,
            can_vote,
        }
    }

    pub(super) fn move_focus(&self, current: Option<Action>, step: isize) -> Option<Action> {
        let options: &[Action] = if self.can_vote {
            &[VOTE_UP.0, VOTE_DOWN.0, SHARE.0]
        } else {
            &[SHARE.0]
        };
        let index = current.and_then(|action| options.iter().position(|choice| *choice == action));
        Some(
            options[index.map_or(0, |i| {
                (i as isize + step).rem_euclid(options.len() as isize) as usize
            })],
        )
    }

    pub(super) fn contains(&self, point: Vec2d) -> bool {
        self.panel.contains(point)
    }

    pub(super) fn action_at(&self, hit: impl Fn(Rect) -> bool) -> Option<Action> {
        self.rows
            .iter()
            .find_map(|(bounds, action, _)| hit(*bounds).then_some(*action))
    }
}

impl Gallery {
    pub(super) fn draw_explore_post_menu(&mut self, cx: &mut Cx2d, frame: Rect) {
        let Some(detail) = &self.explore.detail else {
            return;
        };
        let Some(more) = detail.visible_more_bounds(frame, self.settings.fullscreen_actions) else {
            return;
        };
        let hover_more = detail.hover.is_some_and(|p| more.contains(p));
        if detail.fullscreen {
            self.capsule.color = Vec4f::from_u32(if hover_more { 0x383838ff } else { 0x2e2e2e9e });
            self.capsule.draw_abs(cx, more);
        } else if detail.menu_open || hover_more {
            self.explore_menu_corner.color.w = if detail.menu_open { 9. } else { 10. };
            self.explore_menu_corner.draw_abs(cx, more);
        } else {
            self.capsule.color = Vec4f::from_u32(0xffc87cff);
            self.capsule.draw_abs(cx, more);
        }
        let icon = if detail.fullscreen { 17.6 } else { 24. };
        chrome::glyph(
            cx,
            &mut self.more_icon,
            more.pos + (more.size - dvec2(icon, icon)) * 0.5,
            icon,
            if detail.fullscreen {
                0xffffffff
            } else {
                0x634000ff
            },
        );
        if !detail.menu_open {
            if detail.more_focused {
                self.focus_pill.draw_abs(cx, more);
            }
            return;
        }

        let post = &self.explore.posts[detail.index];
        let site = self
            .explore
            .sites
            .iter()
            .find(|site| site.id == post.site_id);
        let supports_vote = site.is_some_and(|site| site.supports_vote);
        let can_vote = self.can_vote_on(post);
        let max_label = if supports_vote { VOTE_DOWN.1 } else { SHARE.1 };
        let width =
            tags::measure(cx, &mut self.menu_text, max_label) + ROW_CONTENT_INSETS + 2. * PADDING;
        let menu = Layout::new(more, width, supports_vote, can_vote);
        let focus = menu.move_focus(detail.menu_focus, 0);
        self.explore_menu_surface.draw_abs(cx, menu.panel);
        for (bounds, action, label) in &menu.rows {
            let (icon, enabled, active) = match action {
                Action::Vote(1) if post.voted == Some(1) => {
                    (&mut self.explore_vote_up_filled_icon, can_vote, true)
                }
                Action::Vote(-1) if post.voted == Some(-1) => {
                    (&mut self.explore_vote_down_filled_icon, can_vote, true)
                }
                Action::Vote(1) => (&mut self.explore_vote_up_icon, can_vote, false),
                Action::Vote(-1) => (&mut self.explore_vote_down_icon, can_vote, false),
                _ => (&mut self.explore_share_icon, true, false),
            };
            let ink = if active {
                0xffc87cff
            } else if enabled {
                0xffffffff
            } else {
                0xffffff66
            };
            if enabled && detail.hover.is_some_and(|p| bounds.contains(p)) {
                self.explore_menu_row.draw_abs(cx, *bounds);
            }
            if focus == Some(*action) {
                let expanded = within(
                    bounds.pos - dvec2(1., 1.),
                    bounds.size.x + 2.,
                    bounds.size.y + 2.,
                );
                self.explore_menu_focus.draw_abs(cx, expanded);
            }
            chrome::glyph(cx, icon, bounds.pos + dvec2(10., 14.), 20., ink);
            self.menu_text.color = Vec4f::from_u32(ink);
            self.menu_text
                .draw_abs(cx, bounds.pos + dvec2(44., 14.5), label);
        }
        let detail = self.explore.detail.as_mut().unwrap();
        detail.menu_focus = focus;
        detail.menu_layout = Some(menu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_setting_places_more_beside_exit_and_preserves_inline_layout() {
        let post: Post = serde_json::from_str(r#"{"siteId":"fixture","siteName":"Fixture","engine":"e621","remoteId":"1","sourceUrl":"https://example.test/posts/1","read":false,"favorited":false,"favoriteDeclined":false,"tags":[]}"#).unwrap();
        for width in [390., 1024.] {
            let frame = within(dvec2(0., 24.), width, 744.);
            let mut detail = Detail::new(0, 0, &post, None, true);
            assert!(detail.visible_more_bounds(frame, false).is_none());
            let toggle = detail.media_layout(frame).toggle;
            let more = detail.visible_more_bounds(frame, true).unwrap();
            assert_eq!(more.size, toggle.size);
            assert_eq!(more.pos + dvec2(more.size.x + 8., 0.), toggle.pos);
            assert!(detail.favorite_bounds(frame).is_none());
            detail.toggle_fullscreen();
            assert_eq!(
                detail.visible_more_bounds(frame, false),
                Some(more_bounds(frame))
            );
        }
    }

    #[test]
    fn vote_actions_are_above_share_only_for_sites_that_support_voting() {
        for (frame, end) in [
            (within(dvec2(0., 0.), 390., 844.), dvec2(370., 762.)),
            (within(dvec2(0., 24.), 1024., 744.), dvec2(1000., 682.)),
        ] {
            let more = more_bounds(frame);
            assert_eq!(more.pos + dvec2(more.size.x, 0.), end);
            let menu = Layout::new(more, 146., true, true);
            assert_eq!(menu.panel.size.y, 162.);
            assert_eq!(menu.move_focus(None, 0), Some(Action::Vote(1)));
            assert_eq!(
                menu.move_focus(Some(Action::Vote(1)), -1),
                Some(Action::ShareLink)
            );
            let unavailable = Layout::new(more, 146., true, false);
            assert_eq!(unavailable.move_focus(None, 0), Some(Action::ShareLink));
            for (offset, action) in [
                (142., Action::Vote(1)),
                (92., Action::Vote(-1)),
                (42., Action::ShareLink),
            ] {
                let point = end - dvec2(50., offset);
                assert_eq!(menu.action_at(|row| row.contains(point)), Some(action));
            }
            let menu = Layout::new(more, 90., false, false);
            assert_eq!(
                menu.action_at(|row| row.contains(end - dvec2(50., 42.))),
                Some(Action::ShareLink)
            );
            assert_eq!(
                menu.action_at(|row| row.contains(end - dvec2(50., 92.))),
                None
            );
        }
    }
}

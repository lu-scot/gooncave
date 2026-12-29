use super::*;
use makepad_platform::{
    a11y,
    a11y_tree::{ActionRequest, ActionResult, Actions, Node, Role, States, Toggle},
};

const MORE_ID: u64 = live_id!(explore_detail_more).0;
const FAVORITE_ID: u64 = live_id!(explore_detail_favorite).0;
const VOTE_UP_ID: u64 = live_id!(explore_detail_vote_up).0;
const VOTE_DOWN_ID: u64 = live_id!(explore_detail_vote_down).0;
const SHARE_ID: u64 = live_id!(explore_detail_share).0;
const BACK_ID: u64 = live_id!(explore_detail_back).0;
const FULLSCREEN_ID: u64 = live_id!(explore_detail_fullscreen).0;
const PREVIOUS_ID: u64 = live_id!(explore_detail_previous).0;
const NEXT_ID: u64 = live_id!(explore_detail_next).0;

fn visible_bounds(bounds: Rect, frame: Rect) -> Option<Rect> {
    let pos = dvec2(bounds.pos.x.max(frame.pos.x), bounds.pos.y.max(frame.pos.y));
    let end = bounds.pos + bounds.size;
    let limit = frame.pos + frame.size;
    let size = dvec2(end.x.min(limit.x), end.y.min(limit.y)) - pos;
    (size.x > 0. && size.y > 0.).then_some(Rect { pos, size })
}

fn action_info(action: Action, post: &Post) -> Option<(u64, &'static str, Toggle)> {
    Some(match action {
        Action::Favorite => (
            FAVORITE_ID,
            if post.favorited {
                "Unfavorite"
            } else {
                "Favorite"
            },
            if post.favorited {
                Toggle::On
            } else {
                Toggle::Off
            },
        ),
        Action::Vote(1) => (
            VOTE_UP_ID,
            "Vote up",
            if post.voted == Some(1) {
                Toggle::On
            } else {
                Toggle::Off
            },
        ),
        Action::Vote(-1) => (
            VOTE_DOWN_ID,
            "Vote down",
            if post.voted == Some(-1) {
                Toggle::On
            } else {
                Toggle::Off
            },
        ),
        Action::ShareLink => (SHARE_ID, "Share", Toggle::None),
        _ => return None,
    })
}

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
    can_favorite: bool,
}

impl Layout {
    fn new(
        more: Rect,
        width: f64,
        supports_vote: bool,
        can_vote: bool,
        can_favorite: bool,
        quick: Quick,
    ) -> Self {
        let options: Vec<_> = [
            (Quick::Favorite, (Action::Favorite, "Favorite")),
            (Quick::Vote, VOTE_UP),
            (Quick::Vote, VOTE_DOWN),
            (Quick::Share, SHARE),
        ]
        .into_iter()
        .filter_map(|(kind, row)| {
            (kind != quick && (kind != Quick::Vote || supports_vote)).then_some(row)
        })
        .collect();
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
            can_favorite,
        }
    }

    pub(super) fn move_focus(&self, current: Option<Action>, step: isize) -> Option<Action> {
        let options: Vec<_> = self
            .rows
            .iter()
            .filter_map(|(_, action, _)| self.enabled(*action).then_some(*action))
            .collect();
        if options.is_empty() {
            return None;
        }
        let index = current.and_then(|action| options.iter().position(|choice| *choice == action));
        Some(
            options[index.map_or(0, |i| {
                (i as isize + step).rem_euclid(options.len() as isize) as usize
            })],
        )
    }

    fn enabled(&self, action: Action) -> bool {
        match action {
            Action::Vote(_) => self.can_vote,
            Action::Favorite => self.can_favorite,
            _ => true,
        }
    }

    pub(super) fn contains(&self, point: Vec2d) -> bool {
        self.panel.contains(point)
    }

    pub(super) fn action_at(&self, hit: impl Fn(Rect) -> bool) -> Option<Action> {
        self.rows.iter().find_map(|(bounds, action, _)| {
            (self.enabled(*action) && hit(*bounds)).then_some(*action)
        })
    }
}

impl Gallery {
    fn detail_primary_controls(
        &self,
        detail: &Detail,
        frame: Rect,
    ) -> Vec<(u64, Rect, Node, Option<Action>)> {
        let layout = detail.media_layout(frame);
        let mut controls = Vec::new();
        let mut add = |id, bounds, name: &str, action| {
            if let Some(bounds) = visible_bounds(bounds, frame) {
                controls.push((
                    id,
                    bounds,
                    Node {
                        role: Role::Button,
                        name: name.into(),
                        bounds: a11y::semantic_rect(bounds),
                        states: States::FOCUSABLE,
                        actions: Actions::PRESS,
                        ..Default::default()
                    },
                    action,
                ));
            }
        };
        if let Some(back) = layout.back {
            let label = if self.explore.returns_to_library() {
                "Back to library"
            } else if self.explore.collection.is_some() {
                "Back to pool"
            } else {
                self.explore.feed_back_label()
            };
            add(BACK_ID, back, label, Some(Action::Close));
        }
        add(
            FULLSCREEN_ID,
            layout.toggle,
            if detail.fullscreen {
                "Exit fullscreen"
            } else {
                "View fullscreen"
            },
            None,
        );
        if !detail.fullscreen {
            for (direction, id, label) in [(-1, PREVIOUS_ID, "Previous"), (1, NEXT_ID, "Next")] {
                if self.can_step_explore_detail(detail, direction) {
                    add(
                        id,
                        nav_arrows::control(layout.media, direction),
                        label,
                        Some(Action::Step(direction)),
                    );
                }
            }
        }
        controls
    }

    fn detail_menu_controls(&self, cx: &Cx) -> Vec<(u64, Rect, Node, Option<Action>)> {
        let Some(detail) = &self.explore.detail else {
            return Vec::new();
        };
        if self.chrome.drawer || self.chrome.filters || detail.tag_menu.is_some() {
            return Vec::new();
        }
        let frame = self.area.rect(cx);
        let mut controls = if detail.menu_open {
            Vec::new()
        } else {
            self.detail_primary_controls(detail, frame)
        };
        let Some(more) = detail.visible_more_bounds(frame, self.settings.fullscreen_actions) else {
            return controls;
        };
        controls.push((
            MORE_ID,
            more,
            Node {
                role: Role::Button,
                name: "More actions".into(),
                bounds: a11y::semantic_rect(more),
                states: States::FOCUSABLE
                    | if detail.menu_open {
                        States::EXPANDED
                    } else {
                        States::COLLAPSED
                    }
                    | if detail.more_focused {
                        States::FOCUSED
                    } else {
                        States::empty()
                    },
                actions: Actions::PRESS,
                ..Default::default()
            },
            None,
        ));
        let post = &self.explore.posts[detail.index];
        let mut add = |bounds, action, enabled, focused| {
            let Some((id, name, toggle)) = action_info(action, post) else {
                return;
            };
            controls.push((
                id,
                bounds,
                Node {
                    role: Role::Button,
                    name: name.into(),
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE
                        | if enabled {
                            States::empty()
                        } else {
                            States::DISABLED
                        }
                        | if focused {
                            States::FOCUSED
                        } else {
                            States::empty()
                        },
                    actions: if enabled {
                        Actions::PRESS
                    } else {
                        Actions::empty()
                    },
                    toggle,
                    ..Default::default()
                },
                Some(action),
            ));
        };
        if detail.menu_open {
            if let Some(menu) = &detail.menu_layout {
                for &(bounds, action, _) in &menu.rows {
                    add(
                        bounds,
                        action,
                        menu.enabled(action),
                        detail.menu_focus == Some(action),
                    );
                }
            }
        } else if let Some(bounds) = detail.shortcut_bounds(frame) {
            match detail.shortcut {
                Quick::Favorite => add(
                    bounds,
                    Action::Favorite,
                    self.explore.can_favorite(post),
                    false,
                ),
                Quick::Share => add(bounds, Action::ShareLink, true, false),
                Quick::Vote => {
                    let half = bounds.size.x * 0.5;
                    add(
                        within(bounds.pos, half, bounds.size.y),
                        Action::Vote(1),
                        self.can_vote_on(post),
                        false,
                    );
                    add(
                        within(bounds.pos + dvec2(half, 0.), half, bounds.size.y),
                        Action::Vote(-1),
                        self.can_vote_on(post),
                        false,
                    );
                }
                _ => {}
            }
        }
        controls
    }

    pub(in crate::app) fn explore_detail_menu_semantics(
        &self,
        cx: &Cx,
        out: &mut Vec<(u64, Option<u64>, Node)>,
    ) {
        out.extend(
            self.detail_menu_controls(cx)
                .into_iter()
                .map(|(id, _, node, _)| (id, None, node)),
        );
    }

    pub(in crate::app) fn explore_detail_menu_action(
        &mut self,
        cx: &mut Cx,
        request: &ActionRequest,
    ) -> ActionResult {
        if request.action != Actions::PRESS {
            return ActionResult::Unhandled;
        }
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return ActionResult::Unhandled;
        };
        let Some((_, _, _, action)) = self
            .detail_menu_controls(cx)
            .into_iter()
            .find(|(id, _, node, _)| *id == key && node.actions == Actions::PRESS)
        else {
            return ActionResult::Unhandled;
        };
        if key == FULLSCREEN_ID {
            self.explore.detail.as_mut().unwrap().toggle_fullscreen();
        } else if key == MORE_ID {
            let detail = self.explore.detail.as_mut().unwrap();
            if detail.menu_open {
                detail.menu_open = false;
            } else {
                detail.open_menu();
            }
        } else if let Some(action) = action {
            self.explore.detail.as_mut().unwrap().menu_open = false;
            self.apply_explore_detail_action(cx, Some(action));
        }
        self.area.redraw(cx);
        ActionResult::Handled
    }

    pub(super) fn draw_post_shortcut(&mut self, cx: &mut Cx2d, frame: Rect, detail: &Detail) {
        let Some(bounds) = detail.shortcut_bounds(frame) else {
            return;
        };
        let colors = self.palette();
        let post = &self.explore.posts[detail.index];
        let enabled = match detail.shortcut {
            Quick::Favorite => self.explore.can_favorite(post),
            Quick::Vote => self.can_vote_on(post),
            _ => true,
        };
        let hover = enabled && detail.hover.is_some_and(|p| bounds.contains(p));
        let active = detail.shortcut == Quick::Favorite && post.favorited;
        self.capsule.color = Vec4f::from_u32(if active {
            colors.primary
        } else if hover {
            colors.button_hover
        } else {
            colors.muted
        });
        self.capsule.draw_abs(cx, bounds);
        let ink = if active {
            colors.primary_foreground
        } else if enabled {
            colors.foreground
        } else {
            colors.foreground & 0xffffff66
        };
        let origin = bounds.pos + dvec2(12., 12.);
        let icon = match detail.shortcut {
            Quick::Favorite if active => &mut self.explore_filled_heart_icon,
            Quick::Favorite => &mut self.account_heart_icon,
            Quick::Share => &mut self.explore_share_icon,
            Quick::Vote => {
                self.surface.color = Vec4f::from_u32(colors.outline);
                self.surface
                    .draw_abs(cx, within(bounds.pos + dvec2(47.5, 12.), 1., 24.));
                for (i, score) in [1, -1].into_iter().enumerate() {
                    let voted = post.voted == Some(score);
                    let glyph = match (i, voted) {
                        (0, true) => &mut self.explore_vote_up_filled_icon,
                        (0, false) => &mut self.explore_vote_up_icon,
                        (_, true) => &mut self.explore_vote_down_filled_icon,
                        (_, false) => &mut self.explore_vote_down_icon,
                    };
                    chrome::glyph(
                        cx,
                        glyph,
                        origin + dvec2(i as f64 * 48., 0.),
                        24.,
                        if voted { colors.primary } else { ink },
                    );
                }
                return;
            }
            _ => return,
        };
        chrome::glyph(cx, icon, origin, 24., ink);
    }

    pub(super) fn draw_explore_post_menu(&mut self, cx: &mut Cx2d, frame: Rect) {
        let Some(detail) = &self.explore.detail else {
            return;
        };
        let Some(more) = detail.visible_more_bounds(frame, self.settings.fullscreen_actions) else {
            return;
        };
        let colors = self.palette();
        let hover_more = detail.hover.is_some_and(|p| more.contains(p));
        if detail.fullscreen {
            self.capsule.color = Vec4f::from_u32(if hover_more { 0x383838ff } else { 0x2e2e2e9e });
            self.capsule.draw_abs(cx, more);
        } else if detail.menu_open || hover_more {
            self.explore_menu_corner.color = Vec4f::from_u32(colors.primary);
            self.explore_menu_corner.color.w = if detail.menu_open { 9. } else { 10. };
            self.explore_menu_corner.draw_abs(cx, more);
        } else {
            self.capsule.color = Vec4f::from_u32(colors.primary);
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
                colors.primary_foreground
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
        let quick = if detail.fullscreen {
            Quick::None
        } else {
            detail.shortcut
        };
        let max_label = if supports_vote && quick != Quick::Vote {
            VOTE_DOWN.1
        } else if quick != Quick::Favorite {
            "Favorite"
        } else {
            SHARE.1
        };
        let width =
            tags::measure(cx, &mut self.menu_text, max_label) + ROW_CONTENT_INSETS + 2. * PADDING;
        let menu = Layout::new(
            more,
            width,
            supports_vote,
            can_vote,
            self.explore.can_favorite(post),
            quick,
        );
        let focus = menu.move_focus(detail.menu_focus, 0);
        self.explore_menu_row.color = Vec4f::from_u32(colors.button_hover);
        self.explore_menu_focus.color = Vec4f::from_u32(colors.ring);
        self.explore_menu_surface.draw_abs(cx, menu.panel);
        for (bounds, action, label) in &menu.rows {
            let (icon, enabled, active) = match action {
                Action::Favorite if post.favorited => {
                    (&mut self.explore_filled_heart_icon, menu.can_favorite, true)
                }
                Action::Favorite => (&mut self.account_heart_icon, menu.can_favorite, false),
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
                colors.primary
            } else if enabled {
                colors.foreground
            } else {
                colors.foreground & 0xffffff66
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
    fn primary_controls_stay_in_visible_media_edges_at_both_widths() {
        for width in [390., 1024.] {
            let frame = within(dvec2(0., 24.), width, 744.);
            let media = MediaLayout::new(frame, dvec2(480., 320.), false).media;
            for direction in [-1, 1] {
                let bounds = nav_arrows::control(media, direction);
                let visible = visible_bounds(bounds, frame).unwrap();
                assert!((visible.pos - bounds.pos).length() < 0.001);
                assert!((visible.size - bounds.size).length() < 0.001);
            }
            let clipped = within(frame.pos - dvec2(0., 10.), 44., 44.);
            assert_eq!(visible_bounds(clipped, frame).unwrap().size.y, 34.);
            assert!(visible_bounds(within(frame.pos - dvec2(0., 44.), 44., 44.), frame).is_none());
        }
    }

    #[test]
    fn action_names_and_toggle_states_follow_the_post() {
        let mut post: Post = serde_json::from_str(r#"{"siteId":"fixture","siteName":"Fixture","engine":"e621","remoteId":"1","sourceUrl":"https://example.test/posts/1","read":false,"favorited":false,"favoriteDeclined":false,"tags":[]}"#).unwrap();
        assert_eq!(
            action_info(Action::Favorite, &post),
            Some((FAVORITE_ID, "Favorite", Toggle::Off))
        );
        assert_eq!(
            action_info(Action::Vote(1), &post),
            Some((VOTE_UP_ID, "Vote up", Toggle::Off))
        );
        post.favorited = true;
        post.voted = Some(-1);
        assert_eq!(
            action_info(Action::Favorite, &post),
            Some((FAVORITE_ID, "Unfavorite", Toggle::On))
        );
        assert_eq!(
            action_info(Action::Vote(-1), &post),
            Some((VOTE_DOWN_ID, "Vote down", Toggle::On))
        );
        assert_eq!(
            action_info(Action::Vote(1), &post),
            Some((VOTE_UP_ID, "Vote up", Toggle::Off))
        );
        assert_eq!(
            action_info(Action::ShareLink, &post),
            Some((SHARE_ID, "Share", Toggle::None))
        );
        assert_eq!(action_info(Action::Close, &post), None);
    }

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
            assert!(detail.shortcut_bounds(frame).is_none());
            detail.toggle_fullscreen();
            assert_eq!(
                detail.visible_more_bounds(frame, false),
                Some(more_bounds(frame))
            );
        }
    }

    #[test]
    fn post_menu_excludes_the_pinned_group_and_skips_disabled_buttons() {
        use Action::{Favorite, ShareLink, Vote};
        let more = more_bounds(within(dvec2(0., 0.), 390., 844.));
        for (quick, expected) in [
            (Quick::None, vec![Favorite, Vote(1), Vote(-1), ShareLink]),
            (Quick::Vote, vec![Favorite, ShareLink]),
            (Quick::Share, vec![Favorite, Vote(1), Vote(-1)]),
            (Quick::Favorite, vec![Vote(1), Vote(-1), ShareLink]),
        ] {
            let layout = Layout::new(more, 146., true, true, true, quick);
            let mut action = None;
            for expected_action in expected {
                action = layout.move_focus(action, 1);
                assert_eq!(action, Some(expected_action));
            }
            assert_eq!(layout.move_focus(action, 1), layout.move_focus(None, 0));
        }
        let disabled = Layout::new(more, 146., true, false, false, Quick::Share);
        assert!(disabled.move_focus(None, 1).is_none());
        assert!(disabled.action_at(|_| true).is_none());
    }

    #[test]
    fn vote_actions_are_above_share_only_for_sites_that_support_voting() {
        for (frame, end) in [
            (within(dvec2(0., 0.), 390., 844.), dvec2(370., 762.)),
            (within(dvec2(0., 24.), 1024., 744.), dvec2(1000., 682.)),
        ] {
            let more = more_bounds(frame);
            assert_eq!(more.pos + dvec2(more.size.x, 0.), end);
            let menu = Layout::new(more, 146., true, true, true, Quick::Favorite);
            assert_eq!(menu.panel.size.y, 162.);
            assert_eq!(menu.move_focus(None, 0), Some(Action::Vote(1)));
            assert_eq!(
                menu.move_focus(Some(Action::Vote(1)), -1),
                Some(Action::ShareLink)
            );
            let unavailable = Layout::new(more, 146., true, false, true, Quick::Favorite);
            assert_eq!(unavailable.move_focus(None, 0), Some(Action::ShareLink));
            for (offset, action) in [
                (142., Action::Vote(1)),
                (92., Action::Vote(-1)),
                (42., Action::ShareLink),
            ] {
                let point = end - dvec2(50., offset);
                assert_eq!(menu.action_at(|row| row.contains(point)), Some(action));
            }
            let menu = Layout::new(more, 90., false, false, true, Quick::Favorite);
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

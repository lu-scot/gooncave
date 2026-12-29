use super::{cards::Action, chrome, feed_grid::FeedGrid, Gallery};
use makepad_widgets::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Target {
    Tile(usize),
    Play(usize),
    Seek(usize),
    Favorite(usize),
    Vote(usize),
    Cycle(usize),
    Menu,
    Nav(usize),
    CloseMenu,
    Search,
    Chip(usize),
    Shortcut,
    Offline,
    Connect,
    More,
    Skip(usize),
    RetryNotice,
}

#[derive(Default)]
pub(super) struct Keyboard {
    grid: Option<FeedGrid>,
    heads: Vec<usize>,
    viewport: Rect,
    frame: Rect,
    scroll: f64,
    generation: usize,
    focus: Option<Target>,
}

impl Keyboard {
    pub(super) fn clear(&mut self) {
        self.focus = None;
    }

    pub(super) fn dismiss_drawer(&mut self) {
        if matches!(self.focus, Some(Target::Nav(_) | Target::CloseMenu)) {
            self.focus = Some(Target::Menu);
        }
    }

    pub(super) fn update(
        &mut self,
        grid: Option<FeedGrid>,
        heads: Vec<usize>,
        viewport: Rect,
        frame: Rect,
        scroll: f64,
        generation: usize,
    ) {
        if self.generation != generation {
            self.focus = None;
        }
        self.grid = grid;
        self.heads = heads;
        self.viewport = viewport;
        self.frame = frame;
        self.scroll = scroll;
        self.generation = generation;
    }

    fn bounds(&self, head: usize) -> Option<Rect> {
        let index = self.heads.binary_search(&head).ok()?;
        let tile = self.grid.as_ref()?.tile(index)?;
        Some(Rect {
            pos: self.viewport.pos + dvec2(tile.x, tile.y - self.scroll),
            size: dvec2(tile.width, tile.height),
        })
    }

    fn step(&self, targets: &[Target], reverse: bool) -> Option<Target> {
        if targets.is_empty() {
            return None;
        }
        let index = self
            .focus
            .and_then(|focus| targets.iter().position(|&t| t == focus));
        let next = match (index, reverse) {
            (Some(i), true) => (i + targets.len() - 1) % targets.len(),
            (Some(i), false) => (i + 1) % targets.len(),
            (None, true) => targets.len() - 1,
            (None, false) => 0,
        };
        Some(targets[next])
    }
}

impl Target {
    fn head(self) -> usize {
        match self {
            Self::Tile(i)
            | Self::Play(i)
            | Self::Seek(i)
            | Self::Favorite(i)
            | Self::Vote(i)
            | Self::Cycle(i) => i,
            _ => 0,
        }
    }
    fn is_chrome(self) -> bool {
        matches!(
            self,
            Self::Menu
                | Self::Nav(_)
                | Self::CloseMenu
                | Self::Search
                | Self::Chip(_)
                | Self::Shortcut
                | Self::Offline
                | Self::Connect
                | Self::More
                | Self::Skip(_)
                | Self::RetryNotice
        )
    }
    fn kind(self) -> u64 {
        match self {
            Self::Tile(_) => 0,
            Self::Favorite(_) => 1,
            Self::Vote(_) => 2,
            Self::Cycle(_) => 3,
            Self::Menu => 4,
            Self::Nav(_) => 5,
            Self::CloseMenu => 6,
            Self::Search => 7,
            Self::Chip(_) => 8,
            Self::Shortcut => 9,
            Self::Offline => 10,
            Self::Connect => 11,
            Self::Play(_) => 12,
            Self::Seek(_) => 13,
            Self::RetryNotice => 14,
            Self::More => 15,
            Self::Skip(_) => 16,
        }
    }
    fn id(self) -> u64 {
        let index = match self {
            Self::Nav(i) | Self::Chip(i) | Self::Skip(i) => i,
            _ => self.head(),
        };
        live_id!(explore_grid_target)
            .0
            .wrapping_add((index as u64).wrapping_mul(17) + self.kind())
    }
}

impl Gallery {
    pub(in crate::app) fn explore_grid_active(&self) -> bool {
        self.explore.open
            && self.explore.detail.is_none()
            && self.explore.collection.is_none()
            && !self.explore.editing
            && !self.chrome.filters
            && !self.explore.selection.active()
    }

    fn explore_targets(&self) -> Vec<Target> {
        let keyboard = &self.explore.keyboard;
        let mut targets = Vec::new();
        if self.chrome.drawer {
            targets.extend((0..5).map(Target::Nav));
            targets.push(Target::CloseMenu);
            return targets;
        }
        if let Some(grid) = &keyboard.grid {
            for (position, &head) in keyboard.heads.iter().enumerate() {
                let Some(tile) = grid.tile(position) else {
                    continue;
                };
                let active = self.explore.active_copy(head);
                let Some(post) = self.explore.posts.get(active) else {
                    continue;
                };
                targets.push(Target::Tile(head));
                let id = active.to_string();
                if self
                    .explore
                    .inline_video
                    .player
                    .play_control(&id)
                    .is_some_and(|(bounds, _, _)| bounds.size.x > 0. && bounds.size.y > 0.)
                {
                    targets.push(Target::Play(head));
                }
                if self.explore.inline_video.player.seek_control(&id).is_some() {
                    targets.push(Target::Seek(head));
                }
                if self
                    .explore
                    .stacks
                    .as_ref()
                    .and_then(|s| s.members(head))
                    .is_some_and(|s| s.len() > 1)
                {
                    targets.push(Target::Cycle(head));
                }
                if post.site_id == "library" || tile.height < 32. || tile.width < 40. {
                    continue;
                }
                targets.push(Target::Favorite(head));
                if tile.width >= 120.
                    && self
                        .explore
                        .sites
                        .iter()
                        .any(|s| s.id == post.site_id && s.enabled && s.can_vote)
                {
                    targets.push(Target::Vote(head));
                }
            }
        }
        if self.explore.more_button.is_some() {
            targets.push(Target::More);
        }
        targets.extend((0..self.explore.skip_buttons.len()).map(Target::Skip));
        if self.offline_action.is_some() {
            targets.push(Target::Offline);
        }
        if self.explore.connect.is_some() {
            targets.push(Target::Connect);
        }
        if self.retry_notice_bounds().is_some() {
            targets.push(Target::RetryNotice);
        }
        if keyboard.frame.size.x >= chrome::WIDE {
            targets.extend((0..5).map(Target::Nav));
        } else {
            targets.push(Target::Menu);
        }
        targets.extend(
            self.explore_chip_controls()
                .enumerate()
                .map(|(i, _)| Target::Chip(i)),
        );
        if !(self.explore.history() && self.explore.tracking_off) {
            targets.push(Target::Search);
        }
        if self.explore_shortcut().is_some()
            && !(self.explore.history() && self.explore.tracking_off)
        {
            targets.push(Target::Shortcut);
        }
        targets
    }

    fn explore_target_bounds(&self, target: Target) -> Option<Rect> {
        let frame = self.explore.keyboard.frame;
        match target {
            Target::Nav(i) => return Some(chrome::menu_row(frame, i)),
            Target::Menu => {
                return Some(chrome::rect(
                    dvec2(chrome::viewport(frame).pos.x - 8., frame.pos.y + 8.),
                    44.,
                    44.,
                ))
            }
            Target::CloseMenu => {
                return Some(chrome::rect(
                    frame.pos + dvec2(chrome::menu_width(frame.size.x) - 52., 16.),
                    44.,
                    44.,
                ))
            }
            Target::Search => return Some(chrome::lens(frame)),
            Target::Chip(i) => return self.explore_chip_controls().nth(i).map(|(r, _)| r),
            Target::Shortcut => return Some(chrome::shortcut_rect(chrome::lens(frame))),
            Target::Offline => return self.offline_action,
            Target::Connect => return self.explore.connect,
            Target::More => return self.explore.more_button,
            Target::Skip(i) => return self.explore.skip_buttons.get(i).map(|(r, _)| *r),
            Target::RetryNotice => return self.retry_notice_bounds(),
            _ => {}
        }
        let head = target.head();
        if matches!(target, Target::Tile(_)) {
            return self.explore.keyboard.bounds(head);
        }
        let active = self.explore.active_copy(head);
        match target {
            Target::Play(_) => {
                return self
                    .explore
                    .inline_video
                    .player
                    .play_control(&active.to_string())
                    .map(|(bounds, _, _)| bounds)
            }
            Target::Seek(_) => {
                return self
                    .explore
                    .inline_video
                    .player
                    .seek_control(&active.to_string())
                    .map(|(bounds, _, _)| bounds)
            }
            _ => {}
        }
        self.explore.actions.iter().find_map(|&(r, index, action)| {
            let same = match (target, action) {
                (Target::Favorite(_), Action::Favorite) | (Target::Vote(_), Action::Upvote) => {
                    index == active
                }
                (Target::Cycle(_), Action::Cycle) => index == head,
                _ => false,
            };
            same.then_some(r)
        })
    }

    fn activate_explore_target(&mut self, cx: &mut Cx, target: Target) {
        let head = target.head();
        let active = self.explore.active_copy(head);
        match target {
            Target::Tile(_) => self.open_explore_detail(cx, active),
            Target::Play(_) => {
                if let Some(bounds) = self.explore_target_bounds(target) {
                    let center = bounds.pos + bounds.size * 0.5;
                    self.explore_inline_video_tap(cx, center, center);
                }
            }
            Target::Seek(_) => {}
            Target::Favorite(_) => self.toggle_post_favorite(cx, active),
            Target::Vote(_) => self.vote_post(cx, active, 1),
            Target::Cycle(_) => {
                if let Some(stacks) = &mut self.explore.stacks {
                    stacks.cycle(head);
                }
            }
            Target::Menu => {
                if let Some(bounds) = self.explore_target_bounds(target) {
                    self.chrome_tap(
                        cx,
                        self.explore.keyboard.frame,
                        bounds.pos + bounds.size * 0.5,
                    );
                    self.explore.keyboard.focus = Some(Target::CloseMenu);
                }
            }
            Target::CloseMenu => {
                self.chrome.close_overlay(false);
                self.explore.keyboard.dismiss_drawer();
            }
            Target::Nav(_) => {
                if let Some(bounds) = self.explore_target_bounds(target) {
                    self.chrome_tap(
                        cx,
                        self.explore.keyboard.frame,
                        bounds.pos + bounds.size * 0.5,
                    );
                    self.explore.keyboard.focus = None;
                }
            }
            Target::Search => {
                self.explore.keyboard.focus = None;
                self.explore_edit();
            }
            Target::Chip(i) => {
                let bounds = self
                    .explore_chip_controls()
                    .nth(i)
                    .map(|(bounds, _)| bounds);
                if let Some(bounds) = bounds {
                    self.explore_chip_tap(cx, bounds.pos + bounds.size * 0.5);
                }
            }
            Target::Shortcut => match self.explore_shortcut() {
                Some(super::Quick::Subscribe) => {
                    self.explore_panel_action(cx, super::panel::Action::Subscribe)
                }
                Some(super::Quick::Unread) => {
                    self.set_unread(cx, !self.explore.unread);
                    self.restart_explore(cx);
                }
                _ => {}
            },
            Target::Offline => self.close_explore(cx),
            Target::Connect => self.activate_explore_connect(cx),
            Target::More => self.activate_explore_footer(cx),
            Target::Skip(i) => {
                if let Some((_, name)) = self.explore.skip_buttons.get(i) {
                    self.explore.slow_sites.skip(name);
                }
            }
            Target::RetryNotice => {
                self.explore.keyboard.focus = None;
                self.activate_notice_retry(cx);
            }
        }
    }

    pub(in crate::app) fn explore_grid_key(&mut self, cx: &mut Cx, e: &KeyEvent) -> bool {
        if !self.explore_grid_active() || e.modifiers.control || e.modifiers.logo || e.modifiers.alt
        {
            return false;
        }
        if let Some(Target::Seek(head)) = self.explore.keyboard.focus {
            let id = self.explore.active_copy(head).to_string();
            if self
                .explore
                .inline_video
                .player
                .seek_key(cx, &id, e.key_code)
            {
                self.area.redraw(cx);
                return true;
            }
        }
        if !matches!(
            e.key_code,
            KeyCode::Tab | KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
        ) {
            return false;
        }
        let targets = self.explore_targets();
        if e.key_code == KeyCode::Tab {
            let Some(target) = self.explore.keyboard.step(&targets, e.modifiers.shift) else {
                return false;
            };
            self.explore.keyboard.focus = Some(target);
            cx.set_key_focus(self.area);
            if matches!(target, Target::Chip(_))
                || (target == Target::Menu
                    && !self.chrome.covers_header(self.explore.keyboard.frame.pos))
            {
                self.explore.scroll = 0.;
            } else if matches!(target, Target::More | Target::Skip(_)) {
                self.explore.scroll = self.explore.max_scroll;
            }
            if let Some(bounds) = (!target.is_chrome())
                .then(|| self.explore.keyboard.bounds(target.head()))
                .flatten()
            {
                let viewport = self.explore.keyboard.viewport;
                let bottom = viewport.pos.y + viewport.size.y;
                if bounds.pos.y < viewport.pos.y || bounds.size.y > viewport.size.y {
                    self.explore.scroll += bounds.pos.y - viewport.pos.y;
                } else if bounds.pos.y + bounds.size.y > bottom {
                    self.explore.scroll += bounds.pos.y + bounds.size.y - bottom;
                }
                self.explore.scroll = self.explore.scroll.clamp(0., self.explore.max_scroll);
            }
        } else {
            let Some(target) = self.explore.keyboard.focus.filter(|t| targets.contains(t)) else {
                return false;
            };
            if !e.is_repeat {
                self.activate_explore_target(cx, target);
            }
        }
        self.area.redraw(cx);
        true
    }

    pub(super) fn draw_explore_grid_focus(&mut self, cx: &mut Cx2d) {
        if !self.explore_grid_active() {
            return;
        }
        let Some(target) = self
            .explore
            .keyboard
            .focus
            .filter(|target| *target != Target::RetryNotice)
        else {
            return;
        };
        let Some(mut bounds) = self.explore_target_bounds(target) else {
            return;
        };
        bounds.pos -= dvec2(4., 4.);
        bounds.size += dvec2(8., 8.);
        let old = self.focus_box.color;
        self.focus_box.color = Vec4f::from_u32(self.palette().ring);
        self.focus_box.draw_abs(cx, bounds);
        self.focus_box.color = old;
    }

    pub(in crate::app) fn explore_retry_focused(&self) -> bool {
        self.explore.open && self.explore.keyboard.focus == Some(Target::RetryNotice)
    }

    pub(in crate::app) fn explore_grid_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, RangeValue, Role, States},
        };
        if !self.explore_grid_active() {
            return;
        }
        for target in self.explore_targets() {
            // These controls share semantic nodes with Library.
            if matches!(target, Target::Offline | Target::RetryNotice) {
                continue;
            }
            if !target.is_chrome()
                && self
                    .explore
                    .keyboard
                    .bounds(target.head())
                    .and_then(|r| clipped(r, self.explore.keyboard.viewport))
                    .is_none()
            {
                continue;
            }
            let Some(bounds) = self.explore_target_bounds(target) else {
                continue;
            };
            let clip = if target.is_chrome() {
                self.explore.keyboard.frame
            } else {
                self.explore.keyboard.viewport
            };
            let Some(bounds) = clipped(bounds, clip) else {
                continue;
            };
            let post = self
                .explore
                .posts
                .get(self.explore.active_copy(target.head()));
            let chrome_name = match target {
                Target::Menu => Some("Open menu".into()),
                Target::CloseMenu => Some("Close menu".into()),
                Target::Nav(i) => {
                    Some(["Library", "Explore", "Subscriptions", "History", "Settings"][i].into())
                }
                Target::Search => Some("Search".into()),
                Target::Connect => Some(self.explore_connect_label().into()),
                Target::More => self.explore.footer().map(|footer| footer.label().into()),
                Target::Skip(i) => {
                    let button = self.explore.skip_buttons.get(i);
                    button.map(|(_, name)| format!("Skip {name}"))
                }
                Target::Chip(i) => self.explore_chip_controls().nth(i).map(|(_, label)| label),
                Target::Shortcut => Some(match self.explore_shortcut() {
                    Some(super::Quick::Subscribe) => "Subscribe".into(),
                    _ => "Unread only".into(),
                }),
                _ => None,
            };
            if post.is_none() && chrome_name.is_none() {
                continue;
            }
            let name = if let Some(name) = chrome_name {
                name
            } else {
                match target {
                    Target::Tile(_) => {
                        let post = post.unwrap();
                        let mut label = if post.site_id == "library" {
                            format!("Open file from {}", post.site_name)
                        } else {
                            format!("Open post {} from {}", post.remote_id, post.site_name)
                        };
                        let extension = post
                            .file_url
                            .as_deref()
                            .and_then(|url| url.split(['?', '#']).next())
                            .and_then(|path| path.rsplit_once('.').map(|(_, ext)| ext));
                        if post
                            .file_ext
                            .as_deref()
                            .is_some_and(super::detail::video_ext)
                            || extension.is_some_and(super::detail::video_ext)
                        {
                            label.push_str(" (video)");
                        }
                        if let Some(reasons) = self
                            .explore
                            .reasons
                            .get(&(post.site_id.clone(), post.remote_id.clone()))
                            .filter(|r| !r.is_empty())
                        {
                            label.push_str(&format!(", subscribed for {}", reasons.join(", ")));
                        } else if let Some(score) = post.score {
                            label.push_str(&format!(", score {score}"));
                        }
                        if post.parent_id.is_some() || post.has_children {
                            label.push_str(", has related posts");
                        }
                        if super::local_history::unavailable(post, self.offline) {
                            label.push_str(", cannot open while offline");
                        }
                        label
                    }
                    Target::Favorite(_) => format!(
                        "{} post {}",
                        if post.unwrap().favorited {
                            "Unfavorite"
                        } else {
                            "Favorite"
                        },
                        post.unwrap().remote_id
                    ),
                    Target::Vote(_) => format!("Upvote post {}", post.unwrap().remote_id),
                    Target::Cycle(_) => "Switch source".into(),
                    Target::Play(_) => {
                        let post = post.unwrap();
                        let id = self.explore.active_copy(target.head()).to_string();
                        match self.explore.inline_video.player.play_control(&id) {
                            Some((_, true, true)) => "Pause".into(),
                            Some((_, true, false)) => "Play".into(),
                            _ => format!("Play video {} from {}", post.remote_id, post.site_name),
                        }
                    }
                    Target::Seek(_) => "Seek".into(),
                    _ => continue,
                }
            };
            let (role, actions, range) = if let Target::Seek(head) = target {
                let id = self.explore.active_copy(head).to_string();
                let Some((_, position, duration)) =
                    self.explore.inline_video.player.seek_control(&id)
                else {
                    continue;
                };
                (
                    Role::Slider,
                    Actions::SET_VALUE | Actions::INCREMENT | Actions::DECREMENT,
                    Some(RangeValue {
                        min: 0.,
                        max: duration as f64 / 1000.,
                        now: (position.min(duration) / 250 * 250) as f64 / 1000.,
                        step: 0.,
                    }),
                )
            } else {
                (Role::Button, Actions::PRESS, None)
            };
            out.push((
                target.id(),
                None,
                Node {
                    role,
                    name,
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE
                        | if self.explore.keyboard.focus == Some(target) {
                            States::FOCUSED
                        } else {
                            States::empty()
                        },
                    actions,
                    range,
                    ..Default::default()
                },
            ));
        }
    }

    pub(in crate::app) fn explore_grid_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if self.explore_grid_active() {
            let key = cx.a11y.action_part_key(request.node);
            if let Some(target) = self
                .explore_targets()
                .into_iter()
                .find(|t| Some(t.id()) == key && self.explore_target_bounds(*t).is_some())
            {
                if let Target::Seek(head) = target {
                    let id = self.explore.active_copy(head).to_string();
                    if !self
                        .explore
                        .inline_video
                        .player
                        .seek_action(cx, &id, request)
                    {
                        return ActionResult::Unhandled;
                    }
                } else if request.action == Actions::PRESS {
                    self.activate_explore_target(cx, target);
                } else {
                    return ActionResult::Unhandled;
                }
                self.area.redraw(cx);
                return ActionResult::Handled;
            }
        }
        ActionResult::Unhandled
    }
}

fn clipped(bounds: Rect, viewport: Rect) -> Option<Rect> {
    let pos = dvec2(
        bounds.pos.x.max(viewport.pos.x),
        bounds.pos.y.max(viewport.pos.y),
    );
    let end = bounds.pos + bounds.size;
    let limit = viewport.pos + viewport.size;
    let size = dvec2(end.x.min(limit.x), end.y.min(limit.y)) - pos;
    (size.x > 0. && size.y > 0.).then_some(Rect { pos, size })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dismissing_drawer_returns_keyboard_focus_to_menu() {
        let mut keyboard = Keyboard::default();
        for target in [Target::Nav(2), Target::CloseMenu] {
            keyboard.focus = Some(target);
            keyboard.dismiss_drawer();
            assert_eq!(keyboard.focus, Some(Target::Menu));
        }
        keyboard.clear();
        keyboard.dismiss_drawer();
        assert_eq!(keyboard.focus, None);
    }

    #[test]
    fn tab_order_wraps_in_both_directions() {
        let targets = [Target::Tile(2), Target::Favorite(2), Target::Tile(8)];
        let mut keyboard = Keyboard::default();
        assert_eq!(keyboard.step(&targets, false), Some(Target::Tile(2)));
        assert_eq!(keyboard.step(&targets, true), Some(Target::Tile(8)));
        keyboard.focus = Some(Target::Tile(2));
        assert_eq!(keyboard.step(&targets, false), Some(Target::Favorite(2)));
        assert_eq!(keyboard.step(&targets, true), Some(Target::Tile(8)));
        assert_eq!(keyboard.step(&[], false), None);
    }
}

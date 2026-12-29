use crate::app::accounts::list::Face;
use crate::app::{chrome, Gallery, AXIS_THRESHOLD};
use makepad_widgets::*;

const ROW_PAD: f64 = 13.;
const ROW_GAP: f64 = 2.;
const LABEL_HEIGHT: f64 = 20.;
const DESCRIPTION_HEIGHT: f64 = 16.;
const HEADER_HEIGHT: f64 = 60.;
const FOOTER_SPACE: f64 = 86.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::app) enum Action {
    Appearance,
    Accounts,
    Subscriptions,
    Blacklist,
    FileSources,
    MatchingImages,
    Backup,
    Trash,
    Extra,
    Report,
    Update,
    Shortcuts,
    Navigate(usize),
}

struct Item {
    label: &'static str,
    description: &'static str,
    action: Action,
}

const ITEMS: [Item; 11] = [
    Item {
        label: "Appearance",
        description: "Pick light or dark, an accent colour and a style.",
        action: Action::Appearance,
    },
    Item {
        label: "Shortcuts",
        description: "Change the keys that drive the detail view and dialogs.",
        action: Action::Shortcuts,
    },
    Item {
        label: "Accounts",
        description: "Set up your accounts and sync favorites.",
        action: Action::Accounts,
    },
    Item {
        label: "Subscriptions",
        description: "Follow searches, artists and pools across your sites.",
        action: Action::Subscriptions,
    },
    Item {
        label: "File sources",
        description: "Find the sources of your files.",
        action: Action::FileSources,
    },
    Item {
        label: "Matching images",
        description: "Choose what happens when the same image is found more than once.",
        action: Action::MatchingImages,
    },
    Item {
        label: "Blacklist",
        description: "Hide files and booru results by tag.",
        action: Action::Blacklist,
    },
    Item {
        label: "Backup & sync",
        description: "Share your library with your other devices or save a backup.",
        action: Action::Backup,
    },
    Item {
        label: "Trash",
        description: "Restore deleted files before they go for good.",
        action: Action::Trash,
    },
    Item {
        label: "Extra",
        description: "Turn optional features on or off.",
        action: Action::Extra,
    },
    Item {
        label: "Report issue",
        description: "See the latest log and send it on GitHub.",
        action: Action::Report,
    },
];

const DONATE: &str = "https://lu-scot.github.io/gooncave/support.html";
const PRIVACY: &str = "https://lu-scot.github.io/gooncave/privacy.html";
const LOGO: &str = "https://www.instagram.com/laskystar/";
const INSPIRATION: &str = "https://github.com/clynamic/e1547";

fn root_control(action: Action) -> Option<(u64, &'static str)> {
    let (index, label) = if action == Action::Update {
        (ITEMS.len(), "Update available")
    } else {
        let index = ITEMS.iter().position(|item| item.action == action)?;
        (index, ITEMS[index].label)
    };
    Some((
        live_id!(settings_root_control).0.wrapping_add(index as u64),
        label,
    ))
}

#[derive(Default)]
pub(super) struct Root {
    scroll: f64,
    overflow: f64,
    rows: Vec<(Rect, Action)>,
    links: Vec<(Rect, &'static str)>,
    menu: Option<Rect>,
    hover: Option<Vec2d>,
    pressed: Option<Action>,
    focused: Option<Action>,
    viewport: Rect,
    dragging: Option<f64>,
}

fn rect(pos: Vec2d, size: Vec2d) -> Rect {
    Rect { pos, size }
}

fn insets(width: f64) -> (f64, f64, f64) {
    if width >= chrome::WIDE {
        (280., 28., 20.)
    } else if width >= 768. {
        (28., 28., 12.)
    } else {
        (16., 16., 12.)
    }
}

fn measure(cx: &mut Cx2d, font: &mut DrawText, text: &str) -> f64 {
    font.layout(cx, 0., 0., None, false, Align::default(), text)
        .size_in_lpxs
        .width as f64
}

impl Root {
    fn scroll_by(&mut self, delta: f64) {
        self.scroll = (self.scroll + delta).clamp(0., self.overflow);
    }

    fn item_at(&self, point: Vec2d) -> Option<Action> {
        (self.viewport.contains(point) && !self.menu.is_some_and(|r| r.contains(point)))
            .then(|| self.rows.iter().find(|(row, _)| row.contains(point)))
            .flatten()
            .map(|&(_, i)| i)
    }

    fn step_focus(&mut self, backwards: bool) {
        let n = self.rows.len();
        if n == 0 {
            return;
        }
        let focused = self
            .rows
            .iter()
            .position(|&(_, action)| Some(action) == self.focused);
        let next = match focused {
            Some(i) if backwards => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
            None if backwards => n - 1,
            None => 0,
        };
        let row = self.rows[next].0;
        if row.pos.y < self.viewport.pos.y {
            self.scroll_by(row.pos.y - self.viewport.pos.y);
        } else {
            let below = row.pos.y + row.size.y - self.viewport.pos.y - self.viewport.size.y;
            self.scroll_by(below.max(0.));
        }
        self.focused = Some(self.rows[next].1);
    }
}

impl Gallery {
    pub(in crate::app) fn at_settings_root(&self) -> bool {
        self.settings.open
            && !self.settings.appearance
            && !self.settings.shortcuts.open
            && !self.settings.report.open
            && !self.settings.file_sources.open
            && !self.settings.backup.open
            && !self.settings.matching.open
            && !self.settings.extra
    }

    fn settings_root_visible(&self) -> bool {
        self.at_settings_root() && !self.chrome.drawer
    }

    pub(in crate::app) fn settings_root_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        if !self.settings_root_visible() {
            return;
        }
        let root = &self.settings.root;
        for &(bounds, action) in &root.rows {
            let Some((key, label)) = root_control(action) else {
                continue;
            };
            let bounds = bounds.clip((root.viewport.pos, root.viewport.pos + root.viewport.size));
            if bounds.size.x <= 0. || bounds.size.y <= 0. {
                continue;
            }
            out.push((
                key,
                None,
                Node {
                    role: Role::Button,
                    name: label.into(),
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE
                        | if root.focused == Some(action) {
                            States::FOCUSED
                        } else {
                            States::empty()
                        },
                    actions: Actions::PRESS | Actions::FOCUS,
                    ..Default::default()
                },
            ));
        }
        for (i, &(bounds, url)) in root.links.iter().enumerate() {
            let bounds = bounds.clip((root.viewport.pos, root.viewport.pos + root.viewport.size));
            if bounds.size.x <= 0. || bounds.size.y <= 0. {
                continue;
            }
            let label = match url {
                DONATE => "Donate",
                PRIVACY => "Privacy policy",
                LOGO => "laskystar",
                INSPIRATION => "e1547",
                _ => continue,
            };
            out.push((
                live_id!(settings_footer_link).0.wrapping_add(i as u64),
                None,
                Node {
                    role: Role::Link,
                    name: label.into(),
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE,
                    actions: Actions::PRESS,
                    ..Default::default()
                },
            ));
        }
    }

    pub(in crate::app) fn settings_root_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if !self.settings_root_visible() {
            return ActionResult::Unhandled;
        }
        let Some(key) = cx.a11y.action_part_key(request.node) else {
            return ActionResult::Unhandled;
        };
        let root = &mut self.settings.root;
        if let Some(action) = root.rows.iter().find_map(|&(bounds, action)| {
            let clipped = bounds.clip((root.viewport.pos, root.viewport.pos + root.viewport.size));
            (clipped.size.x > 0.
                && clipped.size.y > 0.
                && root_control(action).is_some_and(|(id, _)| id == key))
            .then_some(action)
        }) {
            match request.action {
                Actions::PRESS => cx.action(action),
                Actions::FOCUS => {
                    root.focused = Some(action);
                    cx.set_key_focus(self.area);
                }
                _ => return ActionResult::Unhandled,
            }
            self.area.redraw(cx);
            return ActionResult::Handled;
        }
        if request.action == Actions::PRESS {
            if let Some((_, url)) = root.links.iter().enumerate().find_map(|(i, link)| {
                (live_id!(settings_footer_link).0.wrapping_add(i as u64) == key).then_some(*link)
            }) {
                cx.open_url(url, OpenUrlInPlace::No);
                return ActionResult::Handled;
            }
        }
        ActionResult::Unhandled
    }

    pub(in crate::app) fn settings_root_input(&mut self, cx: &mut Cx, event: &Event) {
        let hit = event.hits(cx, self.area);
        if let Hit::FingerUp(e) = &hit {
            if e.is_over
                && e.device.is_primary_hit()
                && (e.abs - e.abs_start).length() < AXIS_THRESHOLD
                && (self.update_notice_tap(cx, e.abs) || self.setup_tip_tap(cx, e.abs))
            {
                return;
            }
        }
        let frame = self.area.rect(cx);
        let wide = frame.size.x >= chrome::WIDE;
        let root = &mut self.settings.root;
        if !self.chrome.drawer && self.chrome.drawer_progress() > 0. {
            root.pressed = None;
            root.dragging = None;
            return;
        }
        match event {
            Event::Scroll(e) if !self.chrome.drawer => {
                root.scroll_by(e.scroll.y);
                e.handled_y.set(true);
            }
            Event::MouseMove(e) => root.hover = Some(e.abs),
            Event::Pause | Event::FingerCancel(_) => {
                root.pressed = None;
                root.dragging = None;
            }
            Event::KeyDown(e) if !self.chrome.drawer => match e.key_code {
                KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp => {
                    root.step_focus(e.modifiers.shift || e.key_code == KeyCode::ArrowUp)
                }
                KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space if !e.is_repeat => {
                    if let Some(action) = root.focused {
                        cx.action(action)
                    }
                }
                _ => return,
            },
            _ => match hit {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    root.focused = None;
                    root.pressed = root.item_at(e.abs).filter(|_| !self.chrome.drawer);
                    root.dragging = Some(e.abs.y);
                    self.chrome.pointer(e.device.is_touch());
                    if e.device.is_touch() {
                        root.hover = None;
                    }
                }
                Hit::FingerMove(e) if e.move_distance() >= AXIS_THRESHOLD => {
                    root.pressed = None;
                    if !self.chrome.drawer {
                        if let Some(y) = root.dragging.replace(e.abs.y) {
                            root.scroll_by(y - e.abs.y);
                        }
                    }
                }
                Hit::FingerUp(e) => {
                    let pressed = root.pressed.take();
                    root.dragging = None;
                    if !e.device.is_primary_hit()
                        || !e.is_over
                        || (e.abs - e.abs_start).length() >= AXIS_THRESHOLD
                    {
                        self.area.redraw(cx);
                        return;
                    }
                    if self.chrome.drawer
                        || (wide && e.abs.x < frame.pos.x + chrome::menu_width(frame.size.x))
                    {
                        let same = (0..5).find(|&i| {
                            let row = chrome::menu_row(frame, i);
                            row.contains(e.abs) && row.contains(e.abs_start)
                        });
                        self.chrome.close_overlay(true);
                        if let Some(i @ 0..=3) = same {
                            cx.action(Action::Navigate(i));
                        }
                    } else if root
                        .menu
                        .is_some_and(|r| r.contains(e.abs) && r.contains(e.abs_start))
                    {
                        self.chrome.drawer = true;
                    } else if let Some(i) = pressed.filter(|i| root.item_at(e.abs) == Some(*i)) {
                        cx.action(i);
                    } else if let Some((_, url)) = root.links.iter().find(|(r, _)| {
                        root.viewport.contains(e.abs)
                            && r.contains(e.abs)
                            && r.contains(e.abs_start)
                    }) {
                        cx.open_url(url, OpenUrlInPlace::No);
                    }
                }
                _ => return,
            },
        }
        self.area.redraw(cx);
    }

    pub(in crate::app) fn draw_settings_root(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let wide = frame.size.x >= chrome::WIDE;
        let mut root = std::mem::take(&mut self.settings.root);
        let (left, right, top) = insets(frame.size.x);
        let page = self.chrome.page(frame);
        let start = page.pos + dvec2(left, top + HEADER_HEIGHT);
        let available = (frame.size.x - left - right).max(0.);
        let offer = self.settings.update.offer().and_then(|next| {
            let current = &self.settings.update.checked.as_ref()?.current;
            Some((
                format!("GoonCave {} is out", next.trim_start_matches('v')),
                format!("You have {current}. See what's new and get it."),
            ))
        });
        let extra_row = usize::from(offer.is_some());
        let gutter = if wide
            && !cfg!(any(target_os = "android", target_os = "ios"))
            && start.y + (ITEMS.len() + extra_row) as f64 * (62. + ROW_GAP) + FOOTER_SPACE
                > page.pos.y + page.size.y
        {
            15.
        } else {
            0.
        };
        let width = (available - gutter).max(0.);
        let content_width = (width - 94.).max(1.);
        let counter_size = self.counter.text_style.font_size;
        self.counter.text_style.font_size = self.empty_label.text_style.font_size;
        let mut content = rect(start, dvec2(width, page.size.y));
        let full_scroll = self.chrome.scroll_page(page, &mut content, root.scroll);
        let y = content.pos.y - full_scroll;
        let head_y = (page.pos.y + top - root.scroll).max(page.pos.y);
        let heading_visible = self.chrome.covers_header(dvec2(page.pos.x + left, head_y));
        root.viewport = rect(
            dvec2(
                start.x,
                if heading_visible {
                    head_y + 44.
                } else {
                    page.pos.y
                },
            ),
            dvec2(
                width,
                (page.pos.y + page.size.y
                    - if heading_visible {
                        head_y + 44.
                    } else {
                        page.pos.y
                    })
                .max(0.),
            ),
        );
        root.menu =
            (!wide && heading_visible).then(|| rect(dvec2(start.x - 4., head_y), dvec2(40., 44.)));
        let edge = self.edge_frame(frame);
        let mut drawing_viewport = root.viewport;
        if !heading_visible {
            drawing_viewport.pos.y = edge.pos.y;
        }
        drawing_viewport.size.y = (edge.pos.y + edge.size.y - drawing_viewport.pos.y).max(0.);
        cx.begin_turtle(
            Walk {
                abs_pos: Some(drawing_viewport.pos),
                width: Size::Fixed(drawing_viewport.size.x),
                height: Size::Fixed(drawing_viewport.size.y),
                ..Default::default()
            },
            Layout::default(),
        );
        root.rows.clear();
        root.links.clear();
        let indices: Vec<_> = (0..ITEMS.len())
            .filter(|&i| !cfg!(target_os = "ios") || i != 1)
            .collect();
        let mut row_y = y;
        let entries = offer
            .as_ref()
            .map(|(label, description)| {
                (None, label.as_str(), description.as_str(), Action::Update)
            })
            .into_iter()
            .chain(indices.iter().map(|&id| {
                let item = &ITEMS[id];
                (Some(id), item.label, item.description, item.action)
            }));
        for (index, (id, label, description, action)) in entries.enumerate() {
            let lines = chrome::notice_lines(description, content_width, |s| {
                measure(cx, &mut self.counter, s)
            });
            let height = ROW_PAD * 2. + LABEL_HEIGHT + DESCRIPTION_HEIGHT * lines.len() as f64;
            let row = rect(dvec2(start.x, row_y), dvec2(width, height));
            root.rows.push((row, action));
            row_y += height + if id.is_none() { 16. } else { ROW_GAP };
            if row.pos.y + row.size.y < drawing_viewport.pos.y
                || row.pos.y > drawing_viewport.pos.y + drawing_viewport.size.y
            {
                continue;
            }
            let pressed = root.pressed == Some(action);
            let hovered = !self.chrome.drawer
                && root
                    .hover
                    .is_some_and(|point| root.viewport.contains(point) && row.contains(point));
            let face = if pressed || id.is_none() {
                Face::Single
            } else {
                Face::stacked(index - extra_row, indices.len())
            };
            self.draw_segment_with_state(
                cx,
                row,
                face,
                hovered || pressed,
                root.focused == Some(action),
            );
            let icon = match id {
                None => &mut self.update_download_icon,
                Some(0) => &mut self.settings_palette_icon,
                Some(1) => &mut self.settings_keyboard_icon,
                Some(2) => &mut self.settings_users_icon,
                Some(3) => &mut self.rss_icon,
                Some(4) => &mut self.settings_source_icon,
                Some(5) => &mut self.copy_icon,
                Some(6) => &mut self.settings_blacklist_icon,
                Some(7) => &mut self.settings_backup_icon,
                Some(8) => &mut self.delete_icon,
                Some(9) => &mut self.settings_extra_icon,
                _ => &mut self.settings_report_icon,
            };
            chrome::glyph(
                cx,
                icon,
                row.pos + dvec2(17., height * 0.5 - 10.),
                20.,
                if id.is_none() {
                    colors.primary
                } else {
                    colors.muted_foreground
                },
            );
            if id.is_some() {
                chrome::glyph(
                    cx,
                    &mut self.account_next_icon,
                    row.pos + dvec2(width - 33., height * 0.5 - 8.),
                    16.,
                    colors.muted_foreground,
                );
            }
            self.bar_text.color = Vec4f::from_u32(colors.foreground);
            self.bar_text
                .draw_abs(cx, row.pos + dvec2(49., ROW_PAD), label);
            self.counter.color = Vec4f::from_u32(colors.muted_foreground);
            for (i, line) in lines.iter().enumerate() {
                self.counter.draw_abs(
                    cx,
                    row.pos
                        + dvec2(
                            49.,
                            ROW_PAD + LABEL_HEIGHT - 1. + i as f64 * DESCRIPTION_HEIGHT,
                        ),
                    line,
                );
            }
        }
        self.counter.text_style.font_size = counter_size;
        self.settings_footer(cx, &mut root, start.x, row_y + 10., width);
        cx.end_turtle();
        root.overflow = (row_y + FOOTER_SPACE + root.scroll - page.pos.y - page.size.y).max(0.);
        if root.scroll > root.overflow {
            root.scroll = root.overflow;
            self.area.redraw(cx);
        }
        if gutter > 0. && root.overflow > 0. {
            let track = page.size.y - 36.;
            let thumb = (track * page.size.y / (page.size.y + root.overflow)).max(20.);
            self.pill(
                cx,
                rect(
                    page.pos
                        + dvec2(
                            page.size.x - 12.,
                            18. + (track - thumb) * root.scroll / root.overflow,
                        ),
                    dvec2(9., thumb),
                ),
                colors.muted,
            );
        }
        if heading_visible {
            let top = dvec2(start.x, head_y);
            if wide {
                chrome::glyph(
                    cx,
                    &mut self.settings_icon,
                    top + dvec2(0., 5.),
                    34.,
                    colors.primary,
                );
            } else {
                chrome::glyph(
                    cx,
                    &mut self.panel_icon,
                    top + dvec2(1., 9.),
                    26.,
                    colors.primary,
                );
                self.draw_update_dot(cx, top + dvec2(20., 8.), colors.primary);
            }
            self.heading.color = Vec4f::from_u32(colors.primary);
            let title_pos = top + dvec2(if wide { 44. } else { 40. }, -2.);
            self.heading.draw_abs(cx, title_pos, "Settings");
            if self.offline {
                let width = measure(cx, &mut self.heading, "Settings");
                self.draw_offline_badge(cx, dvec2(title_pos.x + width + 8., head_y + 11.));
            }
        }
        self.chrome.settings_root_notice = true;
        self.draw_navigation(cx, frame, Some(4));
        self.chrome.settings_root_notice = false;
        self.draw_notice(cx, frame);
        self.settings.root = root;
    }

    fn settings_footer(&mut self, cx: &mut Cx2d, root: &mut Root, left: f64, top: f64, width: f64) {
        let colors = self.palette();
        self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
        let donate = measure(cx, &mut self.empty_label, "Donate");
        let privacy = measure(cx, &mut self.empty_label, "Privacy policy");
        let x = left + (width - (donate + privacy + 29.)) * 0.5;
        let text_y = top + 14.;
        chrome::glyph(
            cx,
            &mut self.account_heart_icon,
            dvec2(x, text_y + 2.),
            12.,
            colors.muted_foreground,
        );
        self.empty_label
            .draw_abs(cx, dvec2(x + 16., text_y), "Donate");
        self.empty_label
            .draw_abs(cx, dvec2(x + 29. + donate, text_y), "Privacy policy");
        root.links
            .push((rect(dvec2(x, top), dvec2(16. + donate, 44.)), DONATE));
        root.links.push((
            rect(dvec2(x + 29. + donate, top), dvec2(privacy, 44.)),
            PRIVACY,
        ));
        let pieces = [
            ("Logo by ", None),
            ("laskystar", Some(LOGO)),
            (". Inspired by ", None),
            ("e1547", Some(INSPIRATION)),
            (".", None),
        ];
        let total: f64 = pieces
            .iter()
            .map(|(text, _)| measure(cx, &mut self.empty_label, text))
            .sum();
        let mut x = left + (width - total) * 0.5;
        for (text, link) in pieces {
            let pos = dvec2(x, top + 44.);
            self.empty_label.draw_abs(cx, pos, text);
            let w = measure(cx, &mut self.empty_label, text);
            if let Some(url) = link {
                root.links.push((rect(pos, dvec2(w, 16.)), url));
            }
            x += w;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keyboard_focus_brings_offscreen_settings_into_view() {
        let row = |y| rect(dvec2(16., y), dvec2(330., 62.));
        let mut root = Root {
            viewport: rect(dvec2(16., 56.), dvec2(330., 110.)),
            rows: vec![
                (row(72.), Action::Appearance),
                (row(136.), Action::Shortcuts),
                (row(200.), Action::Accounts),
            ],
            overflow: 120.,
            ..Default::default()
        };
        root.step_focus(false);
        assert_eq!((root.focused, root.scroll), (Some(Action::Appearance), 0.));
        root.step_focus(false);
        assert_eq!((root.focused, root.scroll), (Some(Action::Shortcuts), 32.));
    }

    #[test]
    fn settings_menu_reaches_available_subpages_in_reference_order() {
        let supported: Vec<_> = ITEMS.iter().map(|item| item.action).collect();
        assert_eq!(
            supported,
            [
                Action::Appearance,
                Action::Shortcuts,
                Action::Accounts,
                Action::Subscriptions,
                Action::FileSources,
                Action::MatchingImages,
                Action::Blacklist,
                Action::Backup,
                Action::Trash,
                Action::Extra,
                Action::Report
            ]
        );
        assert_eq!(insets(390.), (16., 16., 12.));
        assert_eq!(insets(1024.), (280., 28., 20.));
    }
}

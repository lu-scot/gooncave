use super::*;
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Item {
    Search,
    Explore,
    Subscription,
    Blacklist,
    Cancel,
    Copy,
}
const ITEMS: [Item; 6] = [
    Item::Search,
    Item::Explore,
    Item::Subscription,
    Item::Blacklist,
    Item::Cancel,
    Item::Copy,
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Origin {
    Library,
    Explore,
}

impl Origin {
    fn items(self) -> &'static [Item] {
        match self {
            Self::Library => &ITEMS,
            Self::Explore => &ITEMS[1..],
        }
    }
}

pub(super) fn subscribed(tags: &HashSet<String>, name: &str) -> bool {
    tags.contains(&gooncave_core::normalize_tag(name))
}

fn subscription_label(subscribed: bool) -> &'static str {
    if subscribed {
        "Remove subscription"
    } else {
        "Subscribe"
    }
}

pub(in crate::app) struct Menu {
    name: String,
    origin: Origin,
    artist: bool,
    focus: usize,
    title_width: Cell<f64>,
    press: Option<(Vec2d, Item)>,
}

struct Bounds {
    panel: Rect,
    buttons: Vec<(Rect, Item)>,
}

impl Bounds {
    fn new(frame: Rect, origin: Origin, title_width: f64) -> Self {
        let items = origin.items();
        let explore = origin == Origin::Explore;
        let width = if explore && frame.size.x < 640. {
            (frame.size.x - 32.).max(80.)
        } else {
            (frame.size.x - 32.).clamp(80., 320.)
        };
        let row_step = 38.;
        let height = if explore { 264. } else { 294. };
        let size = dvec2(width, height);
        let panel = Rect {
            pos: frame.pos + (frame.size - size) * 0.5,
            size,
        };
        let buttons = items
            .iter()
            .copied()
            .enumerate()
            .map(|(index, item)| {
                let bounds = if item == Item::Copy {
                    let pos = if explore {
                        let title = title_width.min((width - 86.).max(0.));
                        dvec2((width + title + 4. - 32.) / 2., 25.)
                    } else {
                        dvec2(width - 55., 19.)
                    };
                    Rect {
                        pos: panel.pos + pos,
                        size: dvec2(32., 32.),
                    }
                } else {
                    let separated = if matches!(item, Item::Blacklist | Item::Cancel) {
                        12.
                    } else {
                        0.
                    };
                    Rect {
                        pos: panel.pos
                            + dvec2(
                                25.,
                                match (origin, item) {
                                    (Origin::Explore, Item::Cancel) => 207.,
                                    (Origin::Explore, _) => {
                                        73. + row_step * index as f64 + separated
                                    }
                                    _ => 68. + row_step * index as f64 + separated,
                                },
                            ),
                        size: dvec2(width - 50., if item == Item::Cancel { 32. } else { 36. }),
                    }
                };
                (bounds, item)
            })
            .collect();
        Self { panel, buttons }
    }

    fn target(&self, p: Vec2d) -> Option<Item> {
        if !self.panel.contains(p) {
            return Some(Item::Cancel);
        }
        self.buttons
            .iter()
            .find_map(|(bounds, item)| bounds.contains(p).then_some(*item))
    }
}
impl Menu {
    pub(super) fn new(name: String, artist: bool) -> Self {
        Self::for_origin(name, artist, Origin::Library)
    }

    pub(in crate::app) fn explore(name: String, artist: bool) -> Self {
        Self::for_origin(name, artist, Origin::Explore)
    }

    fn for_origin(name: String, artist: bool, origin: Origin) -> Self {
        Self {
            name,
            artist,
            origin,
            focus: if origin == Origin::Explore {
                origin.items().len() - 1
            } else {
                0
            },
            title_width: Cell::new(0.),
            press: None,
        }
    }
    fn input(&mut self, cx: &mut Cx, event: &Event, area: Area) -> Option<Item> {
        if dismiss_requested(event) {
            return Some(Item::Cancel);
        }
        let items = self.origin.items();
        let bounds = Bounds::new(area.rect(cx), self.origin, self.title_width.get());
        match event {
            Event::KeyDown(e) if !e.is_repeat => match e.key_code {
                KeyCode::ReturnKey | KeyCode::NumpadEnter => return Some(items[0]),
                KeyCode::Delete => return Some(Item::Cancel),
                KeyCode::Space => return Some(items[self.focus]),
                KeyCode::Tab | KeyCode::ArrowDown | KeyCode::ArrowUp => {
                    let back = e.key_code == KeyCode::ArrowUp
                        || (e.key_code == KeyCode::Tab && e.modifiers.shift);
                    self.focus =
                        (self.focus + if back { items.len() - 1 } else { 1 }) % items.len();
                    area.redraw(cx);
                }
                _ => {}
            },
            Event::Pause | Event::FingerCancel(_) => self.press = None,
            _ => match event.hits(cx, area) {
                Hit::FingerDown(e) if e.device.is_primary_hit() => {
                    self.press = bounds.target(e.abs).map(|target| (e.abs, target))
                }
                Hit::FingerMove(e) => {
                    if self
                        .press
                        .is_some_and(|(p, _)| (p - e.abs).length() >= AXIS_THRESHOLD)
                    {
                        self.press = None;
                    }
                }
                Hit::FingerUp(e) => {
                    let (p, target) = self.press.take()?;
                    if e.is_over
                        && e.device.is_primary_hit()
                        && (p - e.abs).length() < AXIS_THRESHOLD
                        && bounds.target(e.abs) == Some(target)
                    {
                        return Some(target);
                    }
                }
                _ => {}
            },
        }
        None
    }
}

impl Gallery {
    pub(super) fn tag_menu_open(&self) -> bool {
        if self.explore.open {
            self.explore
                .detail
                .as_ref()
                .is_some_and(|d| d.tag_menu.is_some())
        } else {
            self.detail.as_ref().is_some_and(|d| d.tag_menu.is_some())
        }
    }

    pub(super) fn tag_menu_input(&mut self, cx: &mut Cx, event: &Event) {
        let active = if self.explore.open {
            self.explore.detail.as_mut().map(|d| &mut d.tag_menu)
        } else {
            self.detail.as_mut().map(|d| &mut d.tag_menu)
        };
        let Some(active) = active else {
            return;
        };
        let Some(menu) = active.as_mut() else {
            return;
        };
        let Some(action) = menu.input(cx, event, self.area) else {
            return;
        };
        let name = menu.name.clone();
        let artist = menu.artist;
        let origin = menu.origin;
        if action != Item::Copy {
            *active = None;
        }
        match action {
            Item::Search => {
                let mut query = self.query.clone();
                query.append_tag(&name);
                let from_history = self.local_history_viewer();
                self.close_viewer(cx, false);
                if from_history {
                    self.close_explore(cx);
                }
                self.chrome.sync_tags = true;
                if self.query != query {
                    self.search(cx, query);
                }
            }
            Item::Copy => {
                cx.copy_to_clipboard(&name);
                self.notices
                    .push_back(imports::Notice::Success(format!("Copied {name}")));
            }
            Item::Explore if origin == Origin::Explore => self.search_explore_tag(cx, &name),
            Item::Explore => self.open_explore(cx, Some(name)),
            Item::Subscription => {
                let desired = !subscribed(&self.subscriptions, &name);
                self.request(cx, Request::Subscribe(name, artist, desired));
            }
            Item::Blacklist => {
                let add = !self
                    .blacklist
                    .contains(&gooncave_core::normalize_tag(&name));
                self.request(cx, Request::Blacklist(name, add));
            }
            Item::Cancel => {}
        }
        self.area.redraw(cx);
    }
    pub(super) fn draw_tag_menu(&mut self, cx: &mut Cx2d, frame: Rect) {
        let menu = if self.explore.open {
            self.explore
                .detail
                .as_ref()
                .and_then(|d| d.tag_menu.as_ref())
        } else {
            self.detail.as_ref().and_then(|d| d.tag_menu.as_ref())
        };
        let Some(menu) = menu else {
            return;
        };
        let mut bounds = Bounds::new(frame, menu.origin, menu.title_width.get());
        let explore = menu.origin == Origin::Explore;
        self.surface.color = Vec4f::from_u32(0x00000080);
        self.surface.draw_abs(cx, frame);
        self.prompt_surface.draw_abs(cx, bounds.panel);
        let blocked = self
            .blacklist
            .contains(&gooncave_core::normalize_tag(&menu.name));
        let is_subscribed = subscribed(&self.subscriptions, &menu.name);
        let title = &mut self.prompt_title;
        let width = bounds.panel.size.x - 88.;
        let mut name = menu.name.as_str();
        let measure = |cx: &mut Cx2d, font: &mut DrawText, s: &str| {
            font.layout(cx, 0., 0., None, false, Align::default(), s)
                .size_in_lpxs
                .width as f64
        };
        if measure(cx, title, name) > width {
            let end = name
                .char_indices()
                .map(|(i, _)| i)
                .take_while(|i| measure(cx, title, &name[..*i]) <= width - 18.)
                .last()
                .unwrap_or(0);
            name = &name[..end];
        }
        let text = if name.len() < menu.name.len() {
            format!("{name}…")
        } else {
            name.into()
        };
        let text_width = measure(cx, title, &text);
        if explore {
            menu.title_width.set(text_width);
            bounds = Bounds::new(frame, menu.origin, text_width);
        }
        let title_pos = if explore {
            dvec2((bounds.panel.size.x - text_width - 36.) / 2., 29.)
        } else {
            dvec2(25., 25.)
        };
        title.draw_abs(cx, bounds.panel.pos + title_pos, &text);
        for (i, (r, item)) in bounds.buttons.iter().copied().enumerate() {
            if i == menu.focus {
                let frame = Rect {
                    pos: r.pos - dvec2(3., 3.),
                    size: r.size + dvec2(6., 6.),
                };
                if explore && item == Item::Copy {
                    let color = self.focus_pill.color;
                    self.focus_pill.color = Vec4f::from_u32(0x93744bff);
                    self.focus_pill.draw_abs(cx, frame);
                    self.focus_pill.color = color;
                } else {
                    self.focus_pill.draw_abs(cx, frame);
                }
            }
            let label = match item {
                Item::Search => "Search in Library",
                Item::Explore => "Search in Explore",
                Item::Subscription => subscription_label(is_subscribed),
                Item::Blacklist if blocked => "Remove from blacklist",
                Item::Blacklist => "Add to blacklist",
                Item::Cancel => "Cancel",
                Item::Copy => {
                    chrome::glyph(
                        cx,
                        &mut self.copy_icon,
                        r.pos + dvec2(8., 8.),
                        16.,
                        if explore { 0xa6a6a6ff } else { 0xffffffff },
                    );
                    continue;
                }
            };
            if item != Item::Cancel {
                let destructive = (item == Item::Blacklist && !blocked)
                    || (!explore && item == Item::Subscription && is_subscribed);
                let fill = Vec4f::from_u32(if destructive { 0xdc2828ff } else { 0x2e2e2eff });
                if explore && item == Item::Blacklist {
                    self.capsule.color = fill;
                    self.capsule.draw_abs(cx, r);
                } else {
                    self.menu_surface.color = fill;
                    self.menu_surface.draw_abs(cx, r);
                    if explore {
                        self.segment.color = fill;
                        let y = if item == Item::Explore { 10. } else { 0. };
                        self.segment.draw_abs(
                            cx,
                            Rect {
                                pos: r.pos + dvec2(0., y),
                                size: dvec2(r.size.x, r.size.y - 10.),
                            },
                        );
                    }
                }
            }
            self.bar_text.color =
                Vec4f::from_u32(if explore && item == Item::Subscription && is_subscribed {
                    0xff6d6dff
                } else {
                    0xffffffff
                });
            let x = (r.size.x - measure(cx, &mut self.bar_text, label)) * 0.5;
            self.bar_text
                .draw_abs(cx, r.pos + dvec2(x, (r.size.y - 18.) * 0.5), label);
        }
    }
}

#[test]
fn menu_buttons_follow_the_current_surface_without_overlap() {
    for width in [320., 390., 1024.] {
        let frame = Rect {
            pos: dvec2(0., 24.),
            size: dvec2(width, 600.),
        };
        for origin in [Origin::Library, Origin::Explore] {
            let bounds = Bounds::new(frame, origin, 88.);
            let visible: Vec<_> = bounds.buttons.iter().map(|(_, item)| *item).collect();
            let expected: &[_] = match origin {
                Origin::Library => &[
                    Item::Search,
                    Item::Explore,
                    Item::Subscription,
                    Item::Blacklist,
                    Item::Cancel,
                    Item::Copy,
                ],
                Origin::Explore => &[
                    Item::Explore,
                    Item::Subscription,
                    Item::Blacklist,
                    Item::Cancel,
                    Item::Copy,
                ],
            };
            assert_eq!(visible, expected);
            if origin == Origin::Explore {
                assert_eq!(
                    bounds.panel.size,
                    dvec2(if width < 640. { width - 32. } else { 320. }, 264.)
                );
                assert_eq!(bounds.buttons[0].0.pos.y - bounds.panel.pos.y, 73.);
                assert_eq!(
                    bounds.buttons[4].0.pos.x - bounds.panel.pos.x,
                    (bounds.panel.size.x + 60.) / 2.
                );
            }
            for (r, item) in &bounds.buttons {
                assert_eq!(bounds.target(r.pos + r.size * 0.5), Some(*item));
            }
            assert_eq!(bounds.target(dvec2(2., 40.)), Some(Item::Cancel));
        }
    }
}

#[test]
fn menu_and_pills_match_normalized_subscription_names() {
    let list = HashSet::from(["test_artist".to_owned()]);
    assert!(subscribed(&list, "Test Artist"));
    assert_eq!(
        subscription_label(subscribed(&list, "Test Artist")),
        "Remove subscription"
    );
    assert_eq!(
        subscription_label(subscribed(&list, "test_artist_2")),
        "Subscribe"
    );
}

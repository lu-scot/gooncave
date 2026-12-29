use super::{filters, Filter, Gallery, Query};
use makepad_widgets::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    ShowMedia,
    ClearFilters,
    Connect,
    Add,
}

impl Action {
    fn key(self) -> u64 {
        live_id!(library_empty_action).0.wrapping_add(self as u64)
    }

    fn label(self) -> &'static str {
        match self {
            Self::ShowMedia => "Show photos and videos",
            Self::ClearFilters => "Clear filters",
            Self::Connect => "Connect an account",
            Self::Add => "Add files",
        }
    }

    fn query(self, query: &Query) -> Option<Query> {
        match self {
            Self::ShowMedia => Some(Query {
                photos: true,
                videos: true,
                ..query.clone()
            }),
            Self::ClearFilters => Some(Query {
                order: query.order,
                ..Query::default()
            }),
            Self::Connect | Self::Add => None,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Empty<'a> {
    Disabled,
    Loading,
    Offline,
    Error(&'a str),
    NoMatch,
    Welcome,
}

impl<'a> Empty<'a> {
    fn state(query: &Query, loading: bool, error: Option<&'a str>, offline: bool) -> Self {
        let narrowed =
            filters(query, offline).any(|(_, f)| !matches!(f, None | Some(Filter::Order)));
        if !query.photos && !query.videos {
            Self::Disabled
        } else if loading {
            Self::Loading
        } else if offline && !narrowed {
            Self::Offline
        } else if let Some(message) = error {
            Self::Error(message)
        } else if narrowed {
            Self::NoMatch
        } else {
            Self::Welcome
        }
    }

    fn action(&self) -> Option<Action> {
        match self {
            Self::Disabled => Some(Action::ShowMedia),
            Self::NoMatch => Some(Action::ClearFilters),
            Self::Welcome => Some(Action::Connect),
            _ => None,
        }
    }
}

fn wave_position(elapsed: Option<f64>) -> (f64, f64) {
    let Some(seconds) = elapsed else {
        return (84., 0.);
    };
    let ease = tween::Easing::CubicBezier {
        x1: 0.4,
        y1: 0.,
        x2: 0.2,
        y2: 1.,
    };
    (
        -84. + 336. * ease.map((seconds / 2.6).fract()),
        20. * (seconds / 1.6).fract(),
    )
}

pub(super) fn visible_bounds(bounds: Rect, viewport: Rect) -> Option<Rect> {
    let pos = dvec2(
        bounds.pos.x.max(viewport.pos.x),
        bounds.pos.y.max(viewport.pos.y),
    );
    let end = bounds.pos + bounds.size;
    let limit = viewport.pos + viewport.size;
    let size = dvec2(end.x.min(limit.x), end.y.min(limit.y)) - pos;
    (size.x > 0. && size.y > 0.).then_some(Rect { pos, size })
}

impl Gallery {
    fn library_empty_controls(&self) -> impl Iterator<Item = (Rect, Action)> + '_ {
        let visible = self.main_page()
            && !self.settings.open
            && !self.settings.update.notes_open()
            && !self.chrome.drawer
            && !self.chrome.filters
            && !self.chrome.add
            && self.files.is_empty();
        self.chrome
            .empty
            .iter()
            .filter_map(move |&(bounds, action)| {
                if !visible {
                    return None;
                }
                visible_bounds(bounds, self.viewport).map(|bounds| (bounds, action))
            })
    }

    pub(in crate::app) fn library_empty_semantics(
        &self,
        out: &mut Vec<(u64, Option<u64>, makepad_platform::a11y_tree::Node)>,
    ) {
        use makepad_platform::{
            a11y,
            a11y_tree::{Actions, Node, Role, States},
        };
        for (bounds, action) in self.library_empty_controls() {
            out.push((
                action.key(),
                None,
                Node {
                    role: Role::Button,
                    name: action.label().into(),
                    bounds: a11y::semantic_rect(bounds),
                    states: States::FOCUSABLE,
                    actions: Actions::PRESS,
                    ..Default::default()
                },
            ));
        }
    }

    pub(in crate::app) fn library_empty_action(
        &mut self,
        cx: &mut Cx,
        request: &makepad_platform::a11y_tree::ActionRequest,
    ) -> makepad_platform::a11y_tree::ActionResult {
        use makepad_platform::a11y_tree::{ActionResult, Actions};
        if request.action == Actions::PRESS {
            let key = cx.a11y.action_part_key(request.node);
            let bounds = self
                .library_empty_controls()
                .find_map(|(bounds, action)| (Some(action.key()) == key).then_some(bounds));
            if let Some(bounds) = bounds {
                self.tap_empty(cx, bounds.pos + bounds.size * 0.5);
                self.area.redraw(cx);
                return ActionResult::Handled;
            }
        }
        ActionResult::Unhandled
    }

    pub(in crate::app) fn draw_wave(&mut self, cx: &mut Cx2d, center: f64, y: f64, width: f64) {
        let elapsed = if tween::tween_ticker_ref(cx).reduced_motion {
            None
        } else {
            self.chrome.wave_frame = cx.new_next_frame();
            Some(
                self.chrome
                    .wave_start
                    .get_or_insert_with(std::time::Instant::now)
                    .elapsed()
                    .as_secs_f64(),
            )
        };
        let (start, shift) = wave_position(elapsed);
        let scale = (width / 240.).min(1.);
        let origin = dvec2(center - 120. * scale, y + 8.);
        self.capsule.begin_many_instances(cx);
        for (x, end) in [(0., (start - 6.).min(240.)), ((start + 78.).max(0.), 240.)] {
            if end > x {
                self.pill(
                    cx,
                    super::rect(
                        origin + dvec2(x, -2.) * scale,
                        (end - x) * scale,
                        4. * scale,
                    ),
                    0x333333ff,
                );
            }
        }
        for x in (start.ceil() as i32).max(2)..=((start + 72.).floor() as i32).min(238) {
            let wave = 3. * ((x as f64 - shift) * std::f64::consts::TAU / 20.).sin();
            self.pill(
                cx,
                super::rect(
                    origin + dvec2(x as f64 - 2., wave - 2.) * scale,
                    4. * scale,
                    4. * scale,
                ),
                self.palette().primary,
            );
        }
        self.capsule.end_many_instances(cx);
    }

    pub(super) fn tap_empty(&mut self, cx: &mut Cx, abs: Vec2d) -> bool {
        let Some(&(_, action)) = self.chrome.empty.iter().find(|(r, _)| r.contains(abs)) else {
            return false;
        };
        if !self.files.is_empty() {
            return false;
        }
        if let Some(query) = action.query(&self.query) {
            self.apply_filters(cx, query);
        } else if action == Action::Connect {
            self.open_accounts(cx);
        } else {
            self.chrome.add = true;
        }
        true
    }

    pub(in crate::app) fn offline_prompt_keys(&mut self, cx: &mut Cx, event: &KeyEvent) -> bool {
        if self.explore_grid_active() {
            self.offline_action_focused = false;
            return false;
        }
        if self.offline_action.is_none()
            || self.chrome.drawer
            || self.explore.editing
            || event.modifiers.control
            || event.modifiers.logo
            || event.modifiers.alt
        {
            return false;
        }
        match event.key_code {
            KeyCode::Tab if !event.is_repeat => {
                self.offline_action_focused = !self.offline_action_focused;
                if self.offline_action_focused {
                    cx.set_key_focus(self.area);
                }
                self.area.redraw(cx);
                self.offline_action_focused
            }
            KeyCode::ReturnKey | KeyCode::NumpadEnter | KeyCode::Space
                if self.offline_action_focused && !event.is_repeat =>
            {
                self.close_explore(cx);
                true
            }
            _ => false,
        }
    }

    pub(in crate::app) fn draw_offline_prompt(
        &mut self,
        cx: &mut Cx2d,
        rect: Rect,
        focused: bool,
    ) -> Rect {
        let colors = self.palette();
        let width = rect.size.x.clamp(1., 480.);
        let middle = rect.pos.x + rect.size.x * 0.5;
        let y = rect.pos.y + 20.;
        let text = "No signal in the cave. Nothing here is saved on this device yet, so it comes back when you reconnect.";
        let align = Align { x: 0.5, y: 0. };
        let old_color = self.empty_text.color;
        self.empty_text.color = Vec4f::from_u32(colors.muted_foreground);
        let layout = self
            .empty_text
            .layout(cx, 0., 0., Some(width as f32), true, align, text);
        self.empty_text.draw_walk_laidout(
            cx,
            Walk {
                abs_pos: Some(dvec2(middle - width * 0.5, y)),
                width: Size::Fixed(width),
                height: Size::fit(),
                ..Default::default()
            },
            &layout,
        );
        self.empty_text.color = old_color;

        let label = "Show downloaded files";
        let button_width =
            (crate::app::tags::measure(cx, &mut self.empty_label, label) + 24.).min(width);
        let button = super::rect(
            dvec2(
                middle - button_width * 0.5,
                y + f64::from(layout.size_in_lpxs.height) + 8.,
            ),
            button_width,
            32.,
        );
        self.pill(cx, button, colors.outline);
        self.pill(
            cx,
            super::rect(button.pos + dvec2(1., 1.), button_width - 2., 30.),
            colors.background,
        );
        let old_color = self.empty_label.color;
        self.empty_label.color = Vec4f::from_u32(colors.foreground);
        self.empty_label.draw_walk(
            cx,
            Walk {
                abs_pos: Some(button.pos + dvec2(0., 6.)),
                width: Size::Fixed(button_width),
                height: Size::fit(),
                ..Default::default()
            },
            align,
            label,
        );
        self.empty_label.color = old_color;
        if focused {
            let mut bounds = button;
            bounds.pos -= dvec2(4., 4.);
            bounds.size += dvec2(8., 8.);
            let old = self.focus_box.color;
            self.focus_box.color = Vec4f::from_u32(colors.ring);
            self.focus_box.draw_abs(cx, bounds);
            self.focus_box.color = old;
        }
        self.offline_action = Some(button);
        button
    }

    pub(in crate::app) fn draw_collection_empty(&mut self, cx: &mut Cx2d, rect: Rect, frame: Rect) {
        let colors = self.palette();
        let width = rect.size.x.clamp(1., 384.);
        let center = rect.pos.x + rect.size.x * 0.5;
        let mut y = rect.pos.y + frame.size.y * 0.1;
        let scale = (width / 144.).min(1.);
        let logos = super::rect(dvec2(center - 72. * scale, y), 144. * scale, 40. * scale);
        let (title, description) = if self.explore.open && self.explore.subscriptions() {
            super::glyph(
                cx,
                &mut self.rss_icon,
                dvec2(center - 23., y),
                46.,
                colors.muted_foreground,
            );
            y += 6.;
            (
                "Your subscriptions",
                "Follow searches, artists and pools to see their latest posts here.",
            )
        } else if self.explore.open && self.explore.history() {
            super::glyph(
                cx,
                &mut self.history_icon,
                dvec2(center - 23., y),
                46.,
                colors.muted_foreground,
            );
            y += 6.;
            (
                "History is off",
                "Turn on History to find posts you’ve seen and files you’ve opened.",
            )
        } else {
            let texture = self.explore_logos.get_or_insert_with(|| {
                let resource = include_bytes!("../../../resources/gallery/ExploreSiteLogos.png");
                match ::image::load_from_memory_with_format(resource, ::image::ImageFormat::Png)
                    .map(|image| image.into_rgba8())
                    .map_err(|error| error.to_string())
                    .and_then(|pixels| {
                        image_cache::ImageBuffer::new(
                            &pixels,
                            pixels.width() as usize,
                            pixels.height() as usize,
                        )
                        .map_err(|error| format!("{error:?}"))
                    }) {
                    Ok(data) => Some(data.into_new_texture(cx)),
                    Err(error) => {
                        eprintln!("[developer] Could not load bundled Explore site logos: {error}");
                        None
                    }
                }
            });
            if let Some(texture) = texture {
                self.picture.border_radius = 0.;
                self.picture.draw_vars.set_texture(0, texture);
                self.picture.draw_abs(cx, logos);
            }

            let (title, description) = if self.explore.open {
                (
                    "Explore GoonCave",
                    "Connect a site to browse posts and search by tag or artist.",
                )
            } else {
                (
                    "Welcome to GoonCave",
                    "Keep your favorites from different sites together in one gallery.",
                )
            };
            (title, description)
        };
        let button = if self.explore.open {
            self.explore_connect_label()
        } else {
            Action::Connect.label()
        };
        let align = Align { x: 0.5, y: 0. };
        let row = |y, width| Walk {
            abs_pos: Some(dvec2(center - width * 0.5, y)),
            width: Size::Fixed(width),
            height: Size::fit(),
            ..Default::default()
        };
        y += logos.size.y + 20.;
        let title_color = self.info_title.color;
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        let old_size = self.info_title.text_style.font_size;
        self.info_title.text_style.font_size = 18.;
        self.info_title
            .draw_walk_with_wrap(cx, row(y, width), align, true, title);
        self.info_title.text_style.font_size = old_size;
        self.info_title.color = title_color;

        y += 44.;
        let layout =
            self.empty_text
                .layout(cx, 0., 0., Some(width as f32), true, align, description);
        self.empty_text
            .draw_walk_laidout(cx, row(y + 2., width), &layout);
        y += 24. * layout.rows.len() as f64 + 20.;

        let button_width = width.min(224.);
        let bounds = super::rect(dvec2(center - button_width * 0.5, y), button_width, 36.);
        self.pill(cx, bounds, colors.primary);
        let old_size = self.empty_label.text_style.font_size;
        let old_color = self.empty_label.color;
        self.empty_label.text_style.font_size = 10.5;
        self.empty_label.color = Vec4f::from_u32(colors.primary_foreground);
        self.empty_label
            .draw_walk(cx, row(y + 8., button_width), align, button);
        self.empty_label.text_style.font_size = old_size;
        self.empty_label.color = old_color;
        if self.explore.open {
            self.explore.connect = Some(bounds);
            return;
        }
        self.chrome.empty.push((bounds, Action::Connect));
        if !cfg!(target_os = "ios") {
            let add = super::rect(
                bounds.pos + dvec2(0., bounds.size.y + 12.),
                button_width,
                36.,
            );
            self.pill(cx, add, colors.button);
            let label = Action::Add.label();
            self.empty_label.text_style.font_size = 10.5;
            self.empty_label.color = Vec4f::from_u32(colors.foreground);
            let text_width = self
                .empty_label
                .layout(cx, 0., 0., None, false, align, label)
                .size_in_lpxs
                .width as f64;
            let icon = dvec2(center - (26. + text_width) * 0.5, add.pos.y + 9.);
            super::glyph(cx, &mut self.add_icon, icon, 18., colors.foreground);
            self.empty_label.draw_abs(cx, icon + dvec2(26., -1.), label);
            self.empty_label.text_style.font_size = old_size;
            self.empty_label.color = old_color;
            self.chrome.empty.push((add, Action::Add));
        }
    }

    pub(in crate::app) fn draw_empty(&mut self, cx: &mut Cx2d, rect: Rect, frame: Rect) {
        let colors = self.palette();
        let state = Empty::state(
            &self.query,
            self.loading || !self.ready || self.scanning,
            self.error.as_deref(),
            self.offline,
        );
        if state != Empty::Loading {
            self.chrome.wave_start = None;
        }

        let action = state.action();
        let width = rect.size.x.max(1.);
        let center = rect.pos.x + width * 0.5;
        let mut y = rect.pos.y - self.grid_scroll + 176.;
        let error;
        let text = match state {
            Empty::Disabled => "Nothing to show: Photos and Videos are both off.",
            Empty::NoMatch => "No files match these filters.",
            Empty::Loading => {
                self.draw_wave(cx, center, y, width);
                y += 32.;
                "Loading files…"
            }
            Empty::Offline => {
                "No signal in the cave, and nothing downloaded to keep you company. Everything else comes back when you reconnect."
            }
            Empty::Error(e) => {
                error = format!("Could not load the library. {e}");
                &error
            }
            Empty::Welcome => {
                let mut area = rect;
                area.pos.y -= self.grid_scroll;
                return self.draw_collection_empty(cx, area, frame);
            }
        };
        let align = Align { x: 0.5, y: 0. };
        let layout = self
            .empty_text
            .layout(cx, 0., 0., Some(width as f32), true, align, text);
        self.empty_text.draw_walk_laidout(
            cx,
            Walk {
                abs_pos: Some(dvec2(center - width * 0.5, y + 2.)),
                width: Size::Fixed(width),
                height: Size::fit(),
                ..Default::default()
            },
            &layout,
        );
        y += 24. * layout.rows.len() as f64 + 8.;
        if let Some(action) = action {
            let label = action.label();
            let w = (self
                .empty_label
                .layout(cx, 0., 0., None, false, align, label)
                .size_in_lpxs
                .width as f64
                + 24.)
                .min(width);
            let h = 32.;
            let bounds = super::rect(dvec2(center - w * 0.5, y), w, h);
            self.pill(cx, bounds, colors.button);
            let previous = self.empty_label.color;
            self.empty_label.color = Vec4f::from_u32(colors.foreground);
            self.empty_label.draw_walk(
                cx,
                Walk {
                    abs_pos: Some(bounds.pos + dvec2(0., h * 0.5 - 8.)),
                    width: Size::Fixed(w),
                    height: Size::fit(),
                    ..Default::default()
                },
                align,
                label,
            );
            self.empty_label.color = previous;
            self.chrome.empty.push((bounds, action));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Order;

    #[test]
    fn empty_controls_have_distinct_keys_and_only_expose_visible_bounds() {
        let actions = [
            Action::ShowMedia,
            Action::ClearFilters,
            Action::Connect,
            Action::Add,
        ];
        let keys: std::collections::HashSet<_> = actions.into_iter().map(Action::key).collect();
        assert_eq!(keys.len(), actions.len());

        let viewport = super::super::rect(dvec2(10., 20.), 100., 80.);
        let bounds = super::super::rect(dvec2(5., 90.), 30., 20.);
        let clipped = visible_bounds(bounds, viewport).unwrap();
        assert_eq!(clipped.pos, dvec2(10., 90.));
        assert_eq!(clipped.size, dvec2(25., 10.));
        assert!(visible_bounds(super::super::rect(dvec2(10., 100.), 30., 20.), viewport).is_none());
    }

    #[test]
    fn wave_traverses_the_track_and_stays_centered_with_reduced_motion() {
        assert_eq!(wave_position(None), (84., 0.));
        assert_eq!(wave_position(Some(0.)), (-84., 0.));
        assert!(wave_position(Some(2.5)).0 > 240.);
        assert_eq!(wave_position(Some(2.6)).0, -84.);
        assert_eq!(wave_position(Some(1.6)).1, 0.);
    }

    #[test]
    fn disabled_media_take_precedence_and_restoring_them_keeps_other_filters() {
        let q = Query {
            photos: false,
            videos: false,
            tags: "cat".into(),
            order: Order::Oldest,
            downloaded: true,
        };
        let state = Empty::state(&q, true, None, false);
        assert_eq!(state, Empty::Disabled);
        let restored = state.action().unwrap().query(&q).unwrap();
        assert_eq!(
            restored,
            Query {
                photos: true,
                videos: true,
                ..q
            }
        );
        let state = Empty::state(&restored, false, None, false);
        assert_eq!(state, Empty::NoMatch);
        let cleared = state.action().unwrap().query(&restored).unwrap();
        assert_eq!(
            cleared,
            Query {
                order: Order::Oldest,
                ..Query::default()
            }
        );
        assert_eq!(
            Empty::state(&cleared, false, None, false).action(),
            Some(Action::Connect)
        );
    }

    #[test]
    fn offline_empty_library_explains_offline_unless_filters_narrow_it() {
        let empty = Query::default();
        assert_eq!(Empty::state(&empty, false, None, true), Empty::Offline);
        assert_eq!(Empty::state(&empty, false, None, true).action(), None);
        assert_eq!(Empty::state(&empty, false, None, false), Empty::Welcome);
        let narrowed = Query {
            tags: "cat".into(),
            ..Query::default()
        };
        assert_eq!(Empty::state(&narrowed, false, None, true), Empty::NoMatch);
    }

    #[test]
    fn loading_wins_over_an_error_as_in_the_web_gallery() {
        let q = Query::default();
        assert_eq!(
            Empty::state(&q, true, Some("read failed"), false),
            Empty::Loading
        );
    }

    #[test]
    fn loading_and_errors_do_not_offer_to_clear_a_valid_search() {
        let q = Query {
            tags: "cat".into(),
            ..Query::default()
        };
        assert_eq!(Empty::state(&q, true, None, false), Empty::Loading);
        assert_eq!(
            Empty::state(&q, false, Some("read failed"), false),
            Empty::Error("read failed")
        );
        assert_eq!(
            Empty::state(&q, false, Some("read failed"), false).action(),
            None
        );
    }
}

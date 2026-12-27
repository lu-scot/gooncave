use super::{filters, Filter, Gallery, Query, CHIP};
use makepad_widgets::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Action {
    ShowMedia,
    ClearFilters,
    Add,
}

impl Action {
    fn label(self) -> &'static str {
        match self {
            Self::ShowMedia => "Show photos and videos",
            Self::ClearFilters => "Clear filters",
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
            Self::Add => None,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Empty<'a> {
    Disabled,
    Loading,
    Error(&'a str),
    NoMatch,
    Welcome,
}

impl<'a> Empty<'a> {
    fn state(query: &Query, loading: bool, error: Option<&'a str>) -> Self {
        if !query.photos && !query.videos {
            Self::Disabled
        } else if let Some(message) = error {
            Self::Error(message)
        } else if loading {
            Self::Loading
        } else if filters(query).any(|(_, f)| !matches!(f, None | Some(Filter::Order))) {
            Self::NoMatch
        } else {
            Self::Welcome
        }
    }

    fn action(&self) -> Option<Action> {
        match self {
            Self::Disabled => Some(Action::ShowMedia),
            Self::NoMatch => Some(Action::ClearFilters),
            Self::Welcome if !cfg!(target_os = "ios") => Some(Action::Add),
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

impl Gallery {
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
                super::PRIMARY,
            );
        }
        self.capsule.end_many_instances(cx);
    }

    pub(super) fn tap_empty(&mut self, cx: &mut Cx, abs: Vec2d) -> bool {
        let Some((r, action)) = self.chrome.empty else {
            return false;
        };
        if !self.files.is_empty() || !r.contains(abs) {
            return false;
        }
        if let Some(query) = action.query(&self.query) {
            self.apply_filters(cx, query);
        } else {
            self.chrome.add = true;
        }
        true
    }

    pub(in crate::app) fn draw_explore_empty(&mut self, cx: &mut Cx2d, rect: Rect, frame: Rect) {
        let width = rect.size.x.clamp(1., 384.);
        let center = rect.pos.x + rect.size.x * 0.5;
        let mut y = rect.pos.y + frame.size.y * 0.1;
        let scale = (width / 144.).min(1.);
        let logos = super::rect(dvec2(center - 72. * scale, y), 144. * scale, 40. * scale);
        let (title, description, button) = if self.explore.subscriptions() {
            super::glyph(
                cx,
                &mut self.rss_icon,
                dvec2(center - 23., y),
                46.,
                super::MUTED,
            );
            y += 6.;
            (
                "Your subscriptions",
                "Follow searches, artists and pools to see their latest posts here.",
                "Configure subscriptions",
            )
        } else if self.explore.history() {
            super::glyph(
                cx,
                &mut self.history_icon,
                dvec2(center - 23., y),
                46.,
                super::MUTED,
            );
            y += 6.;
            (
                "History is off",
                "Turn on History to find posts you’ve seen and files you’ve opened.",
                "Turn on History in Extra",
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

            (
                "Explore GoonCave",
                "Connect a site to browse posts and search by tag or artist.",
                "Connect an account",
            )
        };
        let align = Align { x: 0.5, y: 0. };
        let row = |y, width| Walk {
            abs_pos: Some(dvec2(center - width * 0.5, y)),
            width: Size::Fixed(width),
            height: Size::fit(),
            ..Default::default()
        };
        y += logos.size.y + 20.;
        let old_size = self.info_title.text_style.font_size;
        self.info_title.text_style.font_size = 18.;
        self.info_title
            .draw_walk_with_wrap(cx, row(y, width), align, true, title);
        self.info_title.text_style.font_size = old_size;

        y += 44.;
        let layout =
            self.empty_text
                .layout(cx, 0., 0., Some(width as f32), true, align, description);
        self.empty_text
            .draw_walk_laidout(cx, row(y + 2., width), &layout);
        y += 24. * layout.rows.len() as f64 + 20.;

        let button_width = width.min(224.);
        let bounds = super::rect(dvec2(center - button_width * 0.5, y), button_width, 36.);
        self.pill(cx, bounds, super::PRIMARY);
        let old_size = self.empty_label.text_style.font_size;
        let old_color = self.empty_label.color;
        self.empty_label.text_style.font_size = 10.5;
        self.empty_label.color = Vec4f::from_u32(super::INK);
        self.empty_label
            .draw_walk(cx, row(y + 8., button_width), align, button);
        self.empty_label.text_style.font_size = old_size;
        self.empty_label.color = old_color;
        self.explore.connect = Some(bounds);
    }

    pub(in crate::app) fn draw_empty(&mut self, cx: &mut Cx2d, rect: Rect, frame: Rect) {
        let state = Empty::state(
            &self.query,
            self.loading || !self.ready || self.scanning,
            self.error.as_deref(),
        );
        if state != Empty::Loading {
            self.chrome.wave_start = None;
        }
        let welcome = state == Empty::Welcome;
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
            Empty::Error(e) => {
                error = format!("Could not load the library. {e}");
                &error
            }
            Empty::Welcome => {
                y = rect.pos.y - self.grid_scroll + frame.size.y * 0.1;
                self.title.draw_walk_with_wrap(
                    cx,
                    Walk {
                        abs_pos: Some(dvec2(rect.pos.x, y)),
                        width: Size::Fixed(width),
                        height: Size::fit(),
                        ..Default::default()
                    },
                    Align { x: 0.5, y: 0. },
                    true,
                    "Welcome to GoonCave",
                );
                y += 44.;
                "Keep your favorites from different sites together in one gallery."
            }
        };
        let width = if welcome { width.min(384.) } else { width };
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
            let button_width = if action == Action::Add {
                224.
            } else {
                self.empty_label
                    .layout(cx, 0., 0., None, false, align, label)
                    .size_in_lpxs
                    .width as f64
                    + 24.
            };
            let w = button_width.min(width);
            let h = if action == Action::Add { 44. } else { 32. };
            let bounds = super::rect(dvec2(center - w * 0.5, y), w, h);
            self.pill(cx, bounds, CHIP);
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
            self.chrome.empty = Some((bounds, action));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::Order;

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
        let state = Empty::state(&q, true, None);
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
        let state = Empty::state(&restored, false, None);
        assert_eq!(state, Empty::NoMatch);
        let cleared = state.action().unwrap().query(&restored).unwrap();
        assert_eq!(
            cleared,
            Query {
                order: Order::Oldest,
                ..Query::default()
            }
        );
        assert_eq!(Empty::state(&cleared, false, None), Empty::Welcome);
    }

    #[test]
    fn loading_and_errors_do_not_offer_to_clear_a_valid_search() {
        let q = Query {
            tags: "cat".into(),
            ..Query::default()
        };
        assert_eq!(Empty::state(&q, true, None), Empty::Loading);
        assert_eq!(
            Empty::state(&q, false, Some("read failed")),
            Empty::Error("read failed")
        );
        assert_eq!(Empty::state(&q, false, Some("read failed")).action(), None);
    }
}

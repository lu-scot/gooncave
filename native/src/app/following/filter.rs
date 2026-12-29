use super::super::*;
use crate::explore::Site;
use makepad_widgets::shader::draw_text::TextOverflow;
use std::collections::{HashMap, HashSet};

const PANEL_WIDTH: f64 = 540.;
const PANEL_EDGE: f64 = 24.;
const SECTION_GAP: f64 = 14.;
const LABEL_ROW: f64 = 25.5;
const INPUT_HEIGHT: f64 = 36.;
const PILL_GAP: f64 = 6.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    Dismiss,
    ToggleSite(usize),
    Edit,
    ClearText,
}

#[derive(Default)]
pub(super) struct Filter {
    pub text: String,
    pub hidden: HashSet<String>,
    pub open: bool,
    layout: Option<LayoutRects>,
    scroll: f64,
    hits: Vec<(Rect, usize)>,
}

impl Filter {
    pub(super) fn matches(&self, name: &str) -> bool {
        name.to_lowercase()
            .contains(&self.text.trim().to_lowercase())
    }

    pub(super) fn shows(
        &self,
        name: &str,
        sites: &[Site],
        hits: &HashMap<String, Vec<String>>,
    ) -> bool {
        self.matches(name)
            && (self.hidden.is_empty()
                || hits.get(name).is_some_and(|ids| {
                    sites.iter().any(|site| {
                        site.enabled && !self.hidden.contains(&site.id) && ids.contains(&site.id)
                    })
                }))
    }

    pub(super) fn editor(&self) -> Option<Rect> {
        let mut input = self.layout.filter(|_| self.open)?.input;
        if !self.text.is_empty() {
            input.size.x -= INPUT_HEIGHT;
        }
        Some(input)
    }

    pub(super) fn tap(&self, start: Vec2d, end: Vec2d) -> Option<Action> {
        let layout = self.layout.filter(|_| self.open)?;
        if !layout.bounds.contains(start) && !layout.bounds.contains(end)
            || layout
                .handle
                .is_some_and(|handle| handle.contains(start) && handle.contains(end))
        {
            return Some(Action::Dismiss);
        }
        if layout.input.contains(start) && layout.input.contains(end) {
            let clear = clear_slot(layout.input);
            return Some(
                if !self.text.is_empty() && clear.contains(start) && clear.contains(end) {
                    Action::ClearText
                } else {
                    Action::Edit
                },
            );
        }
        if layout.body.contains(end) && layout.body.contains(start) {
            return self.hits.iter().find_map(|(bounds, index)| {
                (bounds.contains(start) && bounds.contains(end))
                    .then_some(Action::ToggleSite(*index))
            });
        }
        None
    }

    pub(super) fn scroll(&mut self, point: Vec2d, delta: f64) -> bool {
        let Some(layout) = self
            .layout
            .filter(|layout| self.open && layout.body.contains(point))
        else {
            return false;
        };
        let next = (self.scroll + delta).clamp(0., layout.overflow);
        let moved = next != self.scroll;
        self.scroll = next;
        moved
    }
}

#[derive(Clone, Copy)]
struct LayoutRects {
    bounds: Rect,
    body: Rect,
    input: Rect,
    handle: Option<Rect>,
    overflow: f64,
}

fn rect(pos: Vec2d, width: f64, height: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(width, height),
    }
}

fn clear_slot(input: Rect) -> Rect {
    rect(
        input.pos + dvec2(input.size.x - INPUT_HEIGHT, 0.),
        INPUT_HEIGHT,
        INPUT_HEIGHT,
    )
}

fn layout(frame: Rect, body_height: f64) -> LayoutRects {
    let wide = frame.size.x >= chrome::WIDE;
    let (width, edge, handle_h, left, bottom) = if wide {
        (PANEL_WIDTH, PANEL_EDGE, 0., 17., 13.)
    } else {
        (frame.size.x, 0., 20., 16., 12.)
    };
    let top = handle_h + 13.;
    let fixed = top + SECTION_GAP + LABEL_ROW + INPUT_HEIGHT + bottom;
    let visible = ((frame.size.y - 2. * edge - fixed - 16.).max(0.)).min(body_height);
    let height = fixed + visible;
    let origin = frame.pos + frame.size - dvec2(width + edge, height + edge);
    LayoutRects {
        bounds: rect(origin, width, height),
        body: rect(
            origin + dvec2(left, top),
            (width - 2. * left).max(0.),
            visible,
        ),
        input: rect(
            origin + dvec2(left, height - bottom - INPUT_HEIGHT),
            (width - 2. * left).max(0.),
            INPUT_HEIGHT,
        ),
        handle: (!wide).then(|| rect(origin, width, handle_h)),
        overflow: body_height - visible,
    }
}

impl Gallery {
    pub(in crate::app) fn draw_following_filter(&mut self, cx: &mut Cx2d, frame: Rect) {
        let colors = self.palette();
        let wide = frame.size.x >= chrome::WIDE;
        let inside = (if wide {
            PANEL_WIDTH - 34.
        } else {
            frame.size.x - 32.
        })
        .max(0.);
        let pill_height = if wide { 36. } else { 44. };
        let mut x = 0.;
        let mut y = LABEL_ROW;
        let mut sites = Vec::new();
        let mut selected_count = 0;
        for (index, site) in self
            .following
            .sites
            .iter()
            .enumerate()
            .filter(|(_, s)| s.enabled)
        {
            let width = (tags::measure(cx, &mut self.counter, &site.name) + 48.).min(inside);
            if x > 0. && x + width > inside {
                x = 0.;
                y += pill_height + PILL_GAP;
            }
            let selected = !self.following.filter.hidden.contains(&site.id);
            selected_count += usize::from(selected);
            sites.push((
                index,
                rect(dvec2(x, y), width, pill_height),
                site.name.clone(),
                Self::account_logo_index(&site.base_url),
                selected,
            ));
            x += width + PILL_GAP;
        }
        let body_height = y + if sites.is_empty() { 0. } else { pill_height };
        let layout = layout(frame, body_height);
        let filter = &mut self.following.filter;
        filter.layout = Some(layout);
        filter.scroll = filter.scroll.min(layout.overflow);
        let origin = layout.body.pos - dvec2(0., filter.scroll);
        filter.hits.clear();
        for (index, bounds, _, _, _) in &mut sites {
            bounds.pos += origin;
            filter.hits.push((*bounds, *index));
        }
        let has_text = !filter.text.is_empty();

        let mut background = layout.bounds;
        if !wide {
            let edge = self.edge_frame(frame);
            self.surface.color = Vec4f::from_u32(0x00000080);
            self.surface.draw_abs(cx, edge);
            background.size.y += 28.;
        }
        self.sheet.color = Vec4f::from_u32(colors.outline);
        self.sheet.draw_abs(cx, background);
        let inset = dvec2(if wide { 1. } else { 0. }, 1.);
        background.pos += inset;
        background.size -= inset * 2.;
        self.sheet.color = Vec4f::from_u32(colors.popover);
        self.sheet.draw_abs(cx, background);
        if let Some(handle) = layout.handle {
            self.pill(
                cx,
                rect(handle.pos + dvec2(handle.size.x / 2. - 18., 9.), 36., 4.),
                colors.outline,
            );
        }

        if layout.body.size.y > 0. {
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(layout.body.pos),
                    width: Size::Fixed(layout.body.size.x),
                    height: Size::Fixed(layout.body.size.y),
                    ..Default::default()
                },
                Layout::default(),
            );
            self.counter.color = Vec4f::from_u32(colors.muted_foreground);
            self.counter.draw_abs(cx, origin, "Sites");
            if !sites.is_empty() {
                self.counter.draw_abs(
                    cx,
                    origin + dvec2(41., 0.),
                    &format!("{} of {}", selected_count, sites.len()),
                );
            }
            let prior_overflow = self.chip_text.text_overflow;
            self.chip_text.text_overflow = TextOverflow::Ellipsis;
            for (_, bounds, name, logo, selected) in sites {
                if bounds.pos.y + bounds.size.y < layout.body.pos.y
                    || bounds.pos.y > layout.body.pos.y + layout.body.size.y
                {
                    continue;
                }
                self.pill(
                    cx,
                    bounds,
                    if selected {
                        colors.primary
                    } else {
                        colors.muted
                    },
                );
                self.draw_account_logo_with_ink(
                    cx,
                    logo,
                    rect(bounds.pos + dvec2(14., pill_height / 2. - 8.), 16., 16.),
                    if selected {
                        colors.primary_foreground
                    } else {
                        colors.muted_foreground
                    },
                );
                self.chip_text.color = Vec4f::from_u32(if selected {
                    colors.primary_foreground
                } else {
                    colors.foreground
                });
                self.chip_text.draw_walk_with_wrap(
                    cx,
                    Walk {
                        abs_pos: Some(bounds.pos + dvec2(38., pill_height / 2. - 9.)),
                        width: Size::Fixed((bounds.size.x - 48.).max(1.)),
                        ..Default::default()
                    },
                    Align::default(),
                    false,
                    &name,
                );
            }
            self.chip_text.text_overflow = prior_overflow;
            cx.end_turtle();
        }
        self.counter.color = Vec4f::from_u32(colors.muted_foreground);
        self.counter
            .draw_abs(cx, layout.input.pos - dvec2(0., LABEL_ROW), "Filter subscriptions");
        self.pill(cx, layout.input, colors.muted);
        if has_text {
            chrome::glyph(
                cx,
                &mut self.close_icon,
                clear_slot(layout.input).pos + dvec2(10., 10.),
                16.,
                colors.muted_foreground,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn original_filter_anchor_and_controls_at_both_widths() {
        for (size, height, input_y, handle) in [
            (dvec2(1024., 768.), 163., 695., false),
            (dvec2(390., 844.), 190., 796., true),
        ] {
            let body_height = LABEL_ROW + if handle { 44. } else { 36. };
            let geometry = layout(rect(dvec2(0., 0.), size.x, size.y), body_height);
            assert_eq!(geometry.bounds.size.y, height);
            assert_eq!(geometry.input.pos.y, input_y);
            assert_eq!(geometry.handle.is_some(), handle);
            let pill = rect(
                geometry.body.pos + dvec2(0., LABEL_ROW),
                141.,
                body_height - LABEL_ROW,
            );
            let mut filter = Filter {
                open: true,
                layout: Some(geometry),
                hits: vec![(pill, 2)],
                ..Default::default()
            };
            let center = |r: Rect| r.pos + r.size / 2.;
            assert_eq!(
                filter.tap(center(pill), center(pill)),
                Some(Action::ToggleSite(2))
            );
            assert_eq!(
                filter.tap(center(geometry.input), center(geometry.input)),
                Some(Action::Edit)
            );
            assert_eq!(
                filter.tap(dvec2(5., 5.), dvec2(5., 5.)),
                Some(Action::Dismiss)
            );
            assert_eq!(filter.tap(center(geometry.input), dvec2(5., 5.)), None);
            filter.text = "fox".into();
            let clear = center(clear_slot(geometry.input));
            assert_eq!(filter.tap(clear, clear), Some(Action::ClearText));
            assert_eq!(
                filter.editor().unwrap().size.x,
                geometry.input.size.x - INPUT_HEIGHT
            );
        }
    }

    #[test]
    fn name_and_site_filters_keep_the_original_no_hit_rule() {
        let site = |id: &str, enabled| Site {
            account_revision: String::new(),
            id: id.into(),
            name: id.into(),
            engine: "e621".into(),
            base_url: String::new(),
            enabled,
            can_vote: false,
            can_favorite: false,
            supports_vote: true,
        };
        let sites = [
            site("one", true),
            site("two", true),
            site("disabled", false),
        ];
        let hits = HashMap::from([
            ("Fox search".into(), vec!["one".into(), "two".into()]),
            ("Fox only".into(), vec!["one".into(), "disabled".into()]),
        ]);
        let mut filter = Filter {
            text: "  FOX  ".into(),
            ..Default::default()
        };
        assert!(filter.shows("Fox no results", &sites, &hits));
        assert!(!filter.shows("Wolf", &sites, &hits));
        filter.hidden.insert("one".into());
        assert!(filter.shows("Fox search", &sites, &hits));
        assert!(!filter.shows("Fox only", &sites, &hits));
        assert!(!filter.shows("Fox no results", &sites, &hits));
    }

    #[test]
    fn panel_scrolling_is_confined_to_the_visible_body_and_clamped() {
        let geometry = layout(rect(dvec2(0., 0.), 390., 400.), 550.);
        let mut filter = Filter {
            open: true,
            layout: Some(geometry),
            ..Default::default()
        };
        assert!(geometry.overflow > 0.);
        assert!(!filter.scroll(geometry.input.pos, 100.));
        let body = geometry.body.pos + dvec2(4., 4.);
        assert!(filter.scroll(body, 2000.));
        assert_eq!(filter.scroll, geometry.overflow);
        assert!(filter.scroll(body, -2000.));
        assert_eq!(filter.scroll, 0.);
    }
}

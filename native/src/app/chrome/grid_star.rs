use super::{glyph, rect, Gallery};
use crate::app::{tags::measure, viewer_actions::cooldown};
use chrono::{DateTime, Utc};
use makepad_widgets::*;

// GalleryCard's 8 px corner inset and 12 px icon and text.
const INSET: f64 = 8.;
const ICON: f64 = 12.;
const GAP: f64 = 2.;
const HEIGHT: f64 = 20.;

#[derive(Default)]
pub(super) struct State {
    targets: Vec<(usize, Rect)>,
    deadline: Option<DateTime<Utc>>,
    timer: Option<(DateTime<Utc>, Timer)>,
}

impl Gallery {
    pub(in crate::app) fn library_star_width(&mut self, cx: &mut Cx2d, index: usize) -> f64 {
        if !self.stars_enabled {
            return 0.;
        }
        let count = self.files[index].stars.unwrap_or_default().to_string();
        let old_size = self.empty_label.text_style.font_size;
        self.empty_label.text_style.font_size = 9.;
        let width = ICON + GAP + INSET * 2. + measure(cx, &mut self.empty_label, &count);
        self.empty_label.text_style.font_size = old_size;
        width
    }

    pub(in crate::app) fn clear_library_star_frame(&mut self) {
        self.chrome.stars.targets.clear();
        self.chrome.stars.deadline = None;
    }

    pub(in crate::app) fn draw_library_star(
        &mut self,
        cx: &mut Cx2d,
        tile: Rect,
        index: usize,
        now: DateTime<Utc>,
        inline: bool,
    ) {
        let height = if inline { 24. } else { HEIGHT };
        if !self.stars_enabled || tile.size.y < height + INSET {
            return;
        }
        let file = &self.files[index];
        let deadline = file
            .next_star_at
            .as_deref()
            .and_then(|date| {
                DateTime::parse_from_rfc3339(date)
                    .ok()
                    .map(|value| value.to_utc())
            })
            .filter(|&value| value > now);
        let count = file.stars.unwrap_or_default().to_string();
        let old_size = self.empty_label.text_style.font_size;
        let old_color = self.empty_label.color;
        self.empty_label.text_style.font_size = 9.;
        let width = ICON + GAP + INSET * 2. + measure(cx, &mut self.empty_label, &count);
        if width + INSET * 2. > tile.size.x {
            self.empty_label.text_style.font_size = old_size;
            return;
        }
        let bounds = rect(
            tile.pos + tile.size - dvec2(width + INSET, height + INSET),
            width,
            height,
        );
        self.chrome.stars.targets.push((index, bounds));
        if let Some(deadline) = deadline {
            self.chrome.stars.deadline = Some(
                self.chrome
                    .stars
                    .deadline
                    .map_or(deadline, |other| other.min(deadline)),
            );
        }
        let colors = self.palette();
        let (surface, ink) = if deadline.is_some() {
            (colors.primary, colors.primary_foreground)
        } else {
            (colors.tile_control(), colors.foreground)
        };
        self.pill(cx, bounds, surface);
        let icon = if deadline.is_some() {
            &mut self.clock_icon
        } else {
            &mut self.star_icon
        };
        glyph(
            cx,
            icon,
            bounds.pos + dvec2(INSET, (height - ICON) * 0.5),
            ICON,
            ink,
        );
        self.empty_label.color = Vec4f::from_u32(ink);
        self.empty_label.draw_abs(
            cx,
            bounds.pos + dvec2(INSET + ICON + GAP, 2. + (height - HEIGHT) * 0.5),
            &count,
        );
        self.empty_label.color = old_color;
        self.empty_label.text_style.font_size = old_size;
    }

    pub(in crate::app) fn schedule_library_star_clock(&mut self, cx: &mut Cx) {
        let state = &mut self.chrome.stars;
        if state.timer.as_ref().map(|(due, _)| *due) == state.deadline {
            return;
        }
        if let Some((_, timer)) = state.timer.take() {
            cx.stop_timer(timer);
        }
        if let Some(due) = state.deadline {
            let seconds = (due - Utc::now()).num_milliseconds().max(1) as f64 / 1000.;
            state.timer = Some((due, cx.start_timeout(seconds)));
        }
    }

    pub(in crate::app) fn library_star_clock_event(&mut self, cx: &mut Cx, event: &Event) {
        if self
            .chrome
            .stars
            .timer
            .as_ref()
            .is_some_and(|(_, timer)| timer.is_event(event).is_some())
        {
            self.chrome.stars.timer = None;
            self.area.redraw(cx);
        }
    }

    pub(super) fn library_star_controls(&self) -> impl Iterator<Item = (usize, Rect)> + '_ {
        self.chrome.stars.targets.iter().copied()
    }

    pub(in crate::app) fn tap_library_star(&mut self, cx: &mut Cx, pos: DVec2) -> bool {
        if self.chrome.covers_header(pos) {
            return false;
        }
        let index = self
            .library_star_controls()
            .find_map(|(index, bounds)| bounds.contains(pos).then_some(index));
        if let Some(index) = index {
            self.give_library_star(cx, index);
            return true;
        }
        false
    }

    pub(super) fn library_star_label(&self, index: usize, now: DateTime<Utc>) -> String {
        let file = &self.files[index];
        let count = file.stars.unwrap_or_default();
        let unit = if count == 1 { "star" } else { "stars" };
        match cooldown(file.next_star_at.as_deref(), now) {
            Some(hours) => format!("Can get a star again in {hours}h; {count} {unit}"),
            None => format!("Give a star; {count} {unit}"),
        }
    }
}

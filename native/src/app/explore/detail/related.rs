use super::description::{next_section, section_title};
use super::*;
use gooncave_core::ExploreRelatedPost;
use std::ops::Range;

const TILE_WIDTH: f64 = 88.;
const TILE_HEIGHT: f64 = 112.;
const GAP: f64 = 8.;
const STEP: f64 = TILE_WIDTH + GAP;

#[derive(Default)]
pub(in crate::app) struct Related {
    pub(in crate::app) posts: Vec<ExploreRelatedPost>,
    pub(in crate::app) pending: bool,
    pub(in crate::app) images: HashMap<usize, Option<Texture>>,
    viewport: Option<Rect>,
    offset: f64,
}

impl Related {
    pub(in crate::app) fn contains(&self, point: Vec2d) -> bool {
        self.viewport
            .is_some_and(|viewport| viewport.contains(point))
    }

    pub(in crate::app) fn scroll(&mut self, start: Vec2d, dx: f64) -> bool {
        let Some(viewport) = self.viewport.filter(|viewport| viewport.contains(start)) else {
            return false;
        };
        let overflow = overflow(self.posts.len(), viewport.size.x);
        if overflow == 0. || !dx.is_finite() || dx == 0. {
            return false;
        }
        self.offset = (self.offset + dx).clamp(0., overflow);
        true
    }

    pub(in crate::app) fn visible_indices(&self) -> Range<usize> {
        self.viewport.map_or(0..0, |viewport| {
            visible(self.posts.len(), self.offset, viewport.size.x)
        })
    }

    pub(in crate::app) fn tap(&self, start: Vec2d, end: Vec2d) -> Option<usize> {
        let viewport = self.viewport?;
        if (end - start).length() >= AXIS_THRESHOLD {
            return None;
        }
        let at = |point: Vec2d| {
            viewport.contains(point).then(|| {
                let x = point.x - viewport.pos.x + self.offset;
                item_at(self.posts.len(), x)
            })?
        };
        let index = at(end)?;
        (at(start) == Some(index) && !self.posts[index].is_current).then_some(index)
    }

    pub(in crate::app) fn draw(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        y: f64,
        width: f64,
    ) -> f64 {
        self.viewport = None;
        if (self.posts.is_empty() && !self.pending) || width <= 0. {
            return y;
        }
        let y = section_title(g, cx, left, y, "RELATED POSTS");
        let viewport = within(dvec2(left, y), width, TILE_HEIGHT);
        self.viewport = Some(viewport);
        self.offset = self.offset.clamp(0., overflow(self.posts.len(), width));
        cx.begin_turtle(
            Walk {
                abs_pos: Some(viewport.pos),
                width: Size::Fixed(width),
                height: Size::Fixed(TILE_HEIGHT),
                ..Default::default()
            },
            Layout::default(),
        );
        let sheet = g.sheet.color;
        if self.posts.is_empty() {
            for i in 0..2 {
                g.sheet.color = Vec4f::from_u32(g.palette().muted);
                g.sheet.draw_abs(cx, self.tile(viewport, i));
            }
        } else {
            for i in self.visible_indices() {
                self.draw_tile(g, cx, self.tile(viewport, i), i);
            }
        }
        g.sheet.color = sheet;
        cx.end_turtle();
        next_section(g, cx, left, y + TILE_HEIGHT + 4. + 16., width)
    }

    fn tile(&self, viewport: Rect, index: usize) -> Rect {
        within(
            viewport.pos + dvec2(index as f64 * STEP - self.offset, 0.),
            TILE_WIDTH,
            TILE_HEIGHT,
        )
    }

    fn draw_tile(&self, g: &mut Gallery, cx: &mut Cx2d, bounds: Rect, index: usize) {
        let entry = &self.posts[index];
        if entry.is_current {
            let color = g.confirm_button.color;
            g.confirm_button.color = Vec4f::from_u32(g.palette().primary);
            g.confirm_button.draw_abs(cx, bounds);
            g.confirm_button.color = color;
        } else {
            let colors = g.palette();
            chrome::prompt::draw_panel(cx, &mut g.suggestion_surface, bounds, colors);
        }
        let inside = within(
            bounds.pos + dvec2(1., 1.),
            TILE_WIDTH - 2.,
            TILE_HEIGHT - 2.,
        );
        let image = within(inside.pos, inside.size.x, TILE_WIDTH);
        if entry.is_current {
            g.sheet.color = Vec4f::from_u32(g.palette().card);
            g.sheet.draw_abs(cx, image);
            g.surface.color = Vec4f::from_u32(g.palette().card);
            g.surface.draw_abs(
                cx,
                within(image.pos + dvec2(0., TILE_WIDTH - 14.), image.size.x, 14.),
            );
        }
        if let Some(Some(texture)) = self.images.get(&index) {
            let radius = g.picture.border_radius;
            g.picture.border_radius = 6.;
            draw_thumbnail(cx, &mut g.picture, texture, image);
            // The thumbnail shares the card's rounded top and meets the flat caption edge.
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(image.pos + dvec2(0., TILE_WIDTH - 13.)),
                    width: Size::Fixed(image.size.x),
                    height: Size::Fixed(13.),
                    ..Default::default()
                },
                Layout::default(),
            );
            g.picture.border_radius = 0.;
            draw_thumbnail(cx, &mut g.picture, texture, image);
            cx.end_turtle();
            g.picture.border_radius = radius;
        } else if self.images.contains_key(&index)
            || (entry.post.preview_url.is_none() && entry.post.sample_url.is_none())
        {
            draw_label(g, cx, image, "no preview", g.palette().muted_foreground);
        }
        let label = if entry.is_parent {
            "parent".into()
        } else {
            format!("#{}", entry.post.remote_id)
        };
        let caption = within(
            inside.pos + dvec2(0., TILE_WIDTH),
            inside.size.x,
            inside.size.y - TILE_WIDTH,
        );
        draw_label(
            g,
            cx,
            caption,
            &label,
            if entry.is_current {
                g.palette().primary_foreground
            } else {
                g.palette().muted_foreground
            },
        );
    }
}

fn draw_label(g: &mut Gallery, cx: &mut Cx2d, bounds: Rect, label: &str, ink: u32) {
    let color = g.empty_label.color;
    g.empty_label.color = Vec4f::from_u32(ink);
    let width = tags::measure(cx, &mut g.empty_label, label);
    g.empty_label.draw_abs(
        cx,
        bounds.pos
            + dvec2(
                ((bounds.size.x - width) * 0.5).max(0.),
                (bounds.size.y - 16.) * 0.5,
            ),
        label,
    );
    g.empty_label.color = color;
}

fn overflow(count: usize, width: f64) -> f64 {
    (count as f64 * STEP - GAP - width).max(0.)
}

fn item_at(count: usize, x: f64) -> Option<usize> {
    let index = (x / STEP).floor() as usize;
    (x >= 0. && index < count && x - index as f64 * STEP < TILE_WIDTH).then_some(index)
}

fn visible(count: usize, offset: f64, width: f64) -> Range<usize> {
    let first = ((offset + GAP) / STEP).floor() as usize;
    let end = ((offset + width) / STEP).ceil() as usize;
    first.min(count)..end.min(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_window_includes_partial_tiles_but_skips_gaps_and_empty_space() {
        assert_eq!(visible(6, 40., 358.), 0..5);
        assert_eq!(visible(6, 88., 10.), 1..2);
        assert_eq!(visible(6, overflow(6, 358.), 358.), 2..6);
        assert_eq!(visible(0, 0., 358.), 0..0);
        assert_eq!(item_at(6, 87.5), Some(0));
        assert_eq!(item_at(6, 88.), None);
        assert_eq!(item_at(6, 96.), Some(1));
        assert_eq!(item_at(6, 568.), None);
    }
}

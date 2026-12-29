use super::{glyph, rect, Gallery};
use crate::app::{info::format_duration, tags::measure};
use crate::library_sources;
use makepad_widgets::*;

const INSET: f64 = 8.;
const PADDING: f64 = 8.;
const ICON: f64 = 12.;
const GAP: f64 = 2.;
const HEIGHT: f64 = 20.;
const SOURCE_SIZE: f64 = 24.;
const SOURCE_GAP: f64 = 3.2;
const CHIP_FONT: f32 = 9.;
const GAP_BETWEEN_CHIPS: f64 = 2.;

/// Whether a chip on the bottom-left and one on the bottom-right fit on one tile row without touching.
fn bottom_chips_fit(tile_width: f64, left: f64, right: f64) -> bool {
    left + right + INSET * 2. + GAP_BETWEEN_CHIPS <= tile_width
}

fn badge_bounds(tile: Rect, count: usize) -> Option<Rect> {
    if count == 0 || tile.size.y < HEIGHT + INSET * 2. {
        return None;
    }
    let width = PADDING * 2. + ICON * count as f64 + GAP * (count - 1) as f64;
    (tile.size.x >= width + INSET * 2.).then(|| {
        rect(
            tile.pos + dvec2(tile.size.x - INSET - width, INSET),
            width,
            HEIGHT,
        )
    })
}

impl Gallery {
    fn library_sources_for(&self, index: usize) -> Vec<library_sources::SourceBadge> {
        let Some(file) = self.files.get(index) else {
            return Vec::new();
        };
        let mut sources = vec![&file.sources];
        if let Some(members) = self.library_stack_members.get(&index) {
            sources.extend(
                members
                    .iter()
                    .filter(|id| *id != &file.id)
                    .filter_map(|id| {
                        self.library_stacks
                            .loaded_index(id)
                            .and_then(|index| self.files.get(index))
                            .filter(|file| file.id == *id)
                            .map(|file| &file.sources)
                            .or_else(|| self.library_stacks.summary(id).map(|copy| &copy.sources))
                    }),
            );
        }
        library_sources::badges(&sources, self.accounts.sites())
    }

    pub(in crate::app) fn library_source_names(&self, index: usize) -> Vec<String> {
        self.library_sources_for(index)
            .into_iter()
            .map(|badge| badge.label)
            .collect()
    }

    pub(in crate::app) fn draw_library_sources(&mut self, cx: &mut Cx2d, tile: Rect, index: usize) {
        let sources = self.library_sources_for(index);
        self.draw_library_source_stack(cx, tile, &sources);
    }

    /// Draws the combined, informational source badges of a Library stack.
    pub(in crate::app) fn draw_library_source_stack(
        &mut self,
        cx: &mut Cx2d,
        tile: Rect,
        sources: &[library_sources::SourceBadge],
    ) {
        let (shown, hidden) = library_sources::visible_badges(sources);
        let colors = self.palette();
        if tile.size.x >= SOURCE_SIZE + 2. * INSET && tile.size.y >= SOURCE_SIZE + 2. * INSET {
            let full = tile.size.x >= 2. * SOURCE_SIZE + SOURCE_GAP + 2. * INSET
                && tile.size.y >= 2. * SOURCE_SIZE + SOURCE_GAP + 2. * INSET;
            let count = if full {
                shown.len()
            } else {
                shown.len().min(1)
            };
            let origin = tile.pos + dvec2(INSET, INSET);
            for (i, badge) in shown.iter().take(count).enumerate() {
                let pos =
                    origin + dvec2((i % 2) as f64, (i / 2) as f64) * (SOURCE_SIZE + SOURCE_GAP);
                self.pill(
                    cx,
                    rect(pos, SOURCE_SIZE, SOURCE_SIZE),
                    colors.tile_control(),
                );
                let icon = rect(pos + dvec2(4., 4.), 16., 16.);
                let ink = (colors.foreground & 0xffffff00) | 0xb3;
                if badge.key == "local" {
                    glyph(cx, &mut self.image_icon, icon.pos, 16., ink);
                } else {
                    self.draw_account_logo_with_ink(
                        cx,
                        badge.logo_url.as_deref().and_then(Self::account_logo_index),
                        icon,
                        ink,
                    );
                }
            }
            if full && hidden > 0 {
                let i = count;
                let pos =
                    origin + dvec2((i % 2) as f64, (i / 2) as f64) * (SOURCE_SIZE + SOURCE_GAP);
                self.pill(
                    cx,
                    rect(pos, SOURCE_SIZE, SOURCE_SIZE),
                    colors.tile_control(),
                );
                let label = format!("+{hidden}");
                let old_size = self.empty_label.text_style.font_size;
                let old_color = self.empty_label.color;
                self.empty_label.text_style.font_size = 9.;
                self.empty_label.color = Vec4f::from_u32(colors.foreground);
                let width = crate::app::tags::measure(cx, &mut self.empty_label, &label);
                self.empty_label
                    .draw_abs(cx, pos + dvec2((SOURCE_SIZE - width) * 0.5, 5.), &label);
                self.empty_label.text_style.font_size = old_size;
                self.empty_label.color = old_color;
            }
        }
    }

    pub(in crate::app) fn draw_library_badges(&mut self, cx: &mut Cx2d, tile: Rect, index: usize) {
        let file = &self.files[index];
        let remote = file.location_type.as_deref() == Some("REMOTE");
        let related = file.has_relations;
        let Some(bounds) = badge_bounds(tile, remote as usize + related as usize) else {
            return;
        };
        let colors = self.palette();
        self.pill(cx, bounds, colors.tile_control());
        let mut pos = bounds.pos + dvec2(PADDING, (HEIGHT - ICON) / 2.);
        if remote {
            glyph(cx, &mut self.keep_icon, pos, ICON, colors.foreground);
            pos.x += ICON + GAP;
        }
        if related {
            glyph(cx, &mut self.images_icon, pos, ICON, colors.foreground);
        }
    }

    /// The running time of a video tile, hidden while the tile plays inline.
    pub(in crate::app) fn draw_library_duration(
        &mut self,
        cx: &mut Cx2d,
        tile: Rect,
        index: usize,
        playing: bool,
    ) {
        let file = &self.files[index];
        if playing || file.media_type.as_deref() != Some("VIDEO") {
            return;
        }
        let Some(label) = file.duration_ms.and_then(format_duration) else {
            return;
        };
        if tile.size.y < HEIGHT + INSET * 2. {
            return;
        }
        let stars = file.stars.unwrap_or_default().to_string();
        let old_size = self.empty_label.text_style.font_size;
        let old_color = self.empty_label.color;
        self.empty_label.text_style.font_size = CHIP_FONT;
        let label_width = measure(cx, &mut self.empty_label, &label);
        let star_width = if self.stars_enabled {
            ICON + GAP + INSET * 2. + measure(cx, &mut self.empty_label, &stars)
        } else {
            0.
        };
        let width = PADDING * 2. + label_width;
        if bottom_chips_fit(tile.size.x, width, star_width) {
            let bounds = rect(
                tile.pos + dvec2(INSET, tile.size.y - INSET - HEIGHT),
                width,
                HEIGHT,
            );
            let colors = self.palette();
            self.pill(cx, bounds, colors.tile_control());
            self.empty_label.color = Vec4f::from_u32(colors.foreground);
            self.empty_label
                .draw_abs(cx, bounds.pos + dvec2(PADDING, 5.), &label);
        }
        self.empty_label.text_style.font_size = old_size;
        self.empty_label.color = old_color;
    }

    /// The reason a tile without a thumbnail gives, in the same muted text as the empty states.
    pub(in crate::app) fn draw_library_no_preview(
        &mut self,
        cx: &mut Cx2d,
        tile: Rect,
        index: usize,
    ) {
        let text = self.files[index].no_preview_reason();
        if text.is_empty() {
            return;
        }
        let colors = self.palette();
        self.tile_card.color = Vec4f::from_u32(colors.background);
        self.tile_card.draw_abs(cx, tile);
        let width = (tile.size.x - PADDING * 2.).max(1.);
        let old_size = self.empty_text.text_style.font_size;
        let old_color = self.empty_text.color;
        self.empty_text.text_style.font_size = CHIP_FONT;
        self.empty_text.color = Vec4f::from_u32(colors.muted_foreground);
        let align = Align { x: 0.5, y: 0. };
        let layout = self
            .empty_text
            .layout(cx, 0., 0., Some(width as f32), true, align, &text);
        let y = tile.pos.y + (tile.size.y - f64::from(layout.size_in_lpxs.height)) * 0.5;
        self.empty_text.draw_walk_laidout(
            cx,
            Walk {
                abs_pos: Some(dvec2(tile.pos.x + PADDING, y)),
                width: Size::Fixed(width),
                height: Size::fit(),
                ..Default::default()
            },
            &layout,
        );
        self.empty_text.text_style.font_size = old_size;
        self.empty_text.color = old_color;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bottom_chips_leave_a_gap_on_narrow_tiles() {
        assert!(bottom_chips_fit(120., 40., 40.));
        assert!(!bottom_chips_fit(90., 40., 40.));
        assert!(bottom_chips_fit(90., 40., 0.));
    }

    #[test]
    fn badges_stay_in_the_top_right_corner_and_do_not_overflow() {
        let tile = rect(dvec2(20., 30.), 160., 120.);
        assert!(badge_bounds(tile, 0).is_none());
        let one = badge_bounds(tile, 1).unwrap();
        let two = badge_bounds(tile, 2).unwrap();
        assert_eq!(one.pos.x + one.size.x, 172.);
        assert_eq!(two.pos.x + two.size.x, 172.);
        assert_eq!(two.pos.y, 38.);
        assert_eq!(two.size.x - one.size.x, ICON + GAP);
        assert!(badge_bounds(rect(dvec2(0., 0.), 30., 120.), 2).is_none());
        assert!(badge_bounds(rect(dvec2(0., 0.), 160., 20.), 2).is_none());
    }
}

use super::*;
use accounts::list::Face;
use gooncave_core::PoolSubscription;

const GAP_X: f64 = 12.;
const GAP_Y: f64 = 16.;
const MIN_COVER_WIDTH: f64 = 88.;
const COVER_ROWS: usize = 3;
// Makepad DrawImage uses half the rendered corner radius.
const CORNER_RADIUS: f32 = 6.;

#[derive(Default)]
pub(super) struct Covers {
    pub(super) pending: HashSet<String>,
    textures: HashMap<String, Texture>,
    failed: HashSet<String>,
}

impl Covers {
    pub(super) fn clear(&mut self) {
        *self = Self::default();
    }
}

struct Layout {
    columns: usize,
    width: f64,
    image_height: f64,
}

impl Layout {
    fn new(width: f64) -> Self {
        let columns = ((width + GAP_X) / (MIN_COVER_WIDTH + GAP_X))
            .floor()
            .max(1.) as usize;
        let width = ((width - GAP_X * (columns - 1) as f64) / columns as f64).max(1.);
        Self {
            columns,
            width,
            image_height: width * 4. / 3.,
        }
    }

    fn fold(&self, len: usize, expanded: bool) -> (usize, bool) {
        let more = len.div_ceil(self.columns) > COVER_ROWS + 1;
        let rows = if more && !expanded {
            (COVER_ROWS + 1) * self.columns
        } else {
            len
        };
        (rows, more)
    }
}

pub(super) fn clipped(rect: Rect, clip: Rect) -> Option<Rect> {
    let pos = dvec2(rect.pos.x.max(clip.pos.x), rect.pos.y.max(clip.pos.y));
    let end = rect.pos + rect.size;
    let clip_end = clip.pos + clip.size;
    let size = dvec2(end.x.min(clip_end.x), end.y.min(clip_end.y)) - pos;
    (size.x > 0. && size.y > 0.).then_some(Rect { pos, size })
}

impl Gallery {
    pub(in crate::app) fn following_cover_reply(
        &mut self,
        cx: &mut Cx,
        id: usize,
        url: String,
        result: Result<image_cache::ImageBuffer, String>,
    ) {
        let state = &mut self.following;
        if !state.open || state.id != id || !state.covers.pending.remove(&url) {
            return;
        }
        match result {
            Ok(buffer) => {
                state
                    .covers
                    .textures
                    .insert(url, buffer.into_new_texture(cx));
            }
            Err(_) => {
                state.covers.failed.insert(url);
            }
        }
        self.area.redraw(cx);
    }

    pub(super) fn draw_followed_pools(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        viewport: Rect,
        pools: &[&PoolSubscription],
        actions: &mut Vec<(Rect, Action)>,
    ) -> f64 {
        const PAD: f64 = 20.;
        const HEADER: f64 = 58.;
        if pools.is_empty() {
            self.following.covers.textures.clear();
            return 0.;
        }
        let layout = Layout::new(bounds.size.x - 2. * PAD);
        let colors = self.palette();
        let expanded = self.following.expanded[2];
        let (limit, more) = layout.fold(pools.len(), expanded);
        let editing = self.following.editing[2];
        let origin = bounds.pos + dvec2(PAD, HEADER);
        let mut y = origin.y;
        let mut cut = None;
        let mut fade_start = None;
        let mut cards = Vec::new();
        for (row, group) in pools[..limit].chunks(layout.columns).enumerate() {
            let mut row_height = 0f64;
            for (column, pool) in group.iter().enumerate() {
                let x = origin.x + column as f64 * (layout.width + GAP_X);
                let name = self.info_value.layout(
                    cx,
                    0.,
                    0.,
                    Some(layout.width as f32),
                    true,
                    Align::default(),
                    &pool.name,
                );
                let logo = self
                    .following
                    .sites
                    .iter()
                    .find(|site| site.id == pool.site_id)
                    .map(|site| Self::account_logo_index(&site.base_url));
                let first_line_indent = if logo.is_some() { 19. } else { 0. };
                let pages = if pool.post_count == 1 {
                    "page"
                } else {
                    "pages"
                };
                let metadata = format!("{} · {} {pages}", pool.site_name, pool.post_count);
                let meta_size = self.info_value.text_style.font_size;
                self.info_value.text_style.font_size = 9.;
                let meta = self.info_value.layout(
                    cx,
                    first_line_indent,
                    0.,
                    Some(layout.width as f32),
                    true,
                    Align::default(),
                    &metadata,
                );
                self.info_value.text_style.font_size = meta_size;
                let image = Rect {
                    pos: dvec2(x, y),
                    size: dvec2(layout.width, layout.image_height),
                };
                let height = layout.image_height
                    + 12.
                    + name.size_in_lpxs.height as f64
                    + meta.size_in_lpxs.height as f64;
                row_height = row_height.max(height);
                if clipped(
                    Rect {
                        size: dvec2(layout.width, height),
                        ..image
                    },
                    viewport,
                )
                .is_some()
                {
                    cards.push((pool, image, height, logo, name, meta));
                }
            }
            y += row_height;
            if more && !expanded {
                if row + 1 == COVER_ROWS {
                    fade_start = Some(y);
                } else if row == COVER_ROWS {
                    cut = Some(y - row_height / 2.);
                }
            }
            y += GAP_Y;
        }
        let end = cut.unwrap_or(y - GAP_Y);
        let height = end - bounds.pos.y + PAD + if more { 48. } else { 0. };
        self.draw_account_segment(
            cx,
            Rect {
                size: dvec2(bounds.size.x, height),
                ..bounds
            },
            Face::Single,
        );
        self.following_group_header(cx, bounds, viewport, "POOLS", pools.len(), 2, actions);

        let grid = Rect {
            pos: origin,
            size: dvec2(bounds.size.x - 2. * PAD, end - origin.y),
        };
        let mut visible = HashSet::new();
        if let Some(clip) = clipped(grid, viewport) {
            cx.begin_turtle(
                Walk {
                    abs_pos: Some(clip.pos),
                    width: Size::Fixed(clip.size.x),
                    height: Size::Fixed(clip.size.y),
                    ..Default::default()
                },
                super::super::Layout::default(),
            );
            for (pool, image, height, logo, name, meta) in cards {
                let Some(hit) = clipped(
                    Rect {
                        size: dvec2(image.size.x, height),
                        ..image
                    },
                    clip,
                ) else {
                    continue;
                };
                if let Some(url) = &pool.cover_url {
                    visible.insert(url.as_str());
                }
                self.draw_followed_cover(cx, pool.cover_url.as_deref(), image);
                let title_pos = image.pos + dvec2(0., image.size.y + 8.);
                let color = self.info_value.color;
                self.info_value.color = Vec4f::from_u32(colors.foreground);
                self.info_value.draw_walk_laidout(
                    cx,
                    Walk {
                        abs_pos: Some(title_pos),
                        width: Size::Fixed(image.size.x),
                        height: Size::fit(),
                        ..Default::default()
                    },
                    &name,
                );
                let meta_pos = title_pos + dvec2(0., name.size_in_lpxs.height as f64 + 4.);
                if let Some(logo) = logo {
                    self.draw_account_logo_with_ink(
                        cx,
                        logo,
                        Rect {
                            pos: meta_pos + dvec2(0., 1.),
                            size: dvec2(16., 16.),
                        },
                        colors.muted_foreground,
                    );
                }
                let font_size = self.info_value.text_style.font_size;
                self.info_value.text_style.font_size = 9.;
                self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
                self.info_value.draw_walk_laidout(
                    cx,
                    Walk {
                        abs_pos: Some(meta_pos),
                        width: Size::Fixed(image.size.x),
                        height: Size::fit(),
                        ..Default::default()
                    },
                    &meta,
                );
                self.info_value.text_style.font_size = font_size;
                self.info_value.color = color;
                actions.push((
                    hit,
                    Action::OpenPool(
                        pool.site_id.clone(),
                        pool.pool_id.clone(),
                        pool.name.clone(),
                    ),
                ));
                if editing {
                    let remove = Rect {
                        pos: image.pos + dvec2(image.size.x - 38., 6.),
                        size: dvec2(32., 32.),
                    };
                    if let Some(hit) = clipped(remove, clip) {
                        self.pill(cx, remove, 0x000000b3);
                        chrome::glyph(
                            cx,
                            &mut self.close_icon,
                            remove.pos + dvec2(8., 8.),
                            16.,
                            0xffffffff,
                        );
                        if !self.following.busy {
                            actions.push((
                                hit,
                                Action::Write(Job::Pool(
                                    pool.site_id.clone(),
                                    pool.pool_id.clone(),
                                    pool.name.clone(),
                                    false,
                                )),
                            ));
                        }
                    }
                }
            }
            if let Some(start) = fade_start {
                self.following_fold_fade.color = Vec4f::from_u32(colors.section);
                self.following_fold_fade.draw_abs(
                    cx,
                    Rect {
                        pos: dvec2(grid.pos.x, start),
                        size: dvec2(grid.size.x, end - start),
                    },
                );
            }
            cx.end_turtle();
        }
        self.following
            .covers
            .textures
            .retain(|url, _| visible.contains(url.as_str()));
        if more {
            self.draw_following_expand(
                cx,
                Rect {
                    pos: dvec2(origin.x, end + 4.),
                    size: dvec2(112., 44.),
                },
                viewport,
                2,
                actions,
            );
        }
        height + 12.
    }

    fn draw_followed_cover(&mut self, cx: &mut Cx2d, url: Option<&str>, bounds: Rect) {
        let colors = self.palette();
        let covers = &mut self.following.covers;
        if let Some(texture) = url.and_then(|url| covers.textures.get(url)) {
            let radius = self.picture.border_radius;
            self.picture.border_radius = CORNER_RADIUS;
            draw_thumbnail(cx, &mut self.picture, texture, bounds);
            self.picture.border_radius = radius;
            return;
        }
        let color = self.active_more.color;
        self.active_more.color = Vec4f::from_u32(colors.background);
        self.active_more.draw_abs(cx, bounds);
        self.active_more.color = color;
        if let Some(url) = url {
            if !self.following.busy
                && !covers.failed.contains(url)
                && covers.pending.len() < worker::EXPLORE_THUMB_LIMIT
                && covers.pending.insert(url.to_owned())
            {
                self.request(
                    cx,
                    Request::FollowingCover(self.following.id, url.to_owned()),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cover_columns_fit_mobile_and_desktop_and_fold_only_a_long_list() {
        let phone = Layout::new(318.);
        assert_eq!(phone.columns, 3);
        assert_eq!(phone.image_height / phone.width, 4. / 3.);
        assert_eq!(phone.fold(12, false), (12, false));
        assert_eq!(phone.fold(13, false), (12, true));
        assert_eq!(phone.fold(13, true), (13, true));
        let desktop = Layout::new(676.);
        assert_eq!(desktop.columns, 6);
        assert_eq!(desktop.fold(13, false), (13, false));
    }

    #[test]
    fn cover_hit_area_stops_at_the_visible_edge() {
        let clip = Rect {
            pos: dvec2(0., 60.),
            size: dvec2(100., 210.),
        };
        let card = Rect {
            pos: dvec2(0., 40.),
            size: dvec2(100., 160.),
        };
        assert_eq!(
            clipped(card, clip),
            Some(Rect {
                pos: dvec2(0., 60.),
                size: dvec2(100., 140.)
            })
        );
        assert!(clipped(
            card,
            Rect {
                pos: dvec2(0., 200.),
                ..clip
            }
        )
        .is_none());
    }
}

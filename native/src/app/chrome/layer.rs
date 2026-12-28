use super::{rect, Gallery};
use crate::app::selection::Selection;
use crate::{app::GAP, masonry::Tile};
use makepad_widgets::*;
use std::time::Instant;

const HALF: f64 = GAP / 2.;
const GROW: f64 = HALF + 0.5;
const RADIUS: f64 = 16.;
pub(in crate::app) const FLOW: f64 = 0.3;

fn near(d: f64) -> bool {
    (-1.0..=GAP + 1.).contains(&d)
}

fn corners(tile: Rect, others: &[Rect]) -> ([f64; 4], Vec2d) {
    let mut room = [(RADIUS + GROW)
        .min(tile.size.x / 2. + GROW)
        .min(tile.size.y / 2. + GROW); 4];
    let mut shared = [0.; 4];
    let end = tile.pos + tile.size;
    for other in others {
        let far = other.pos + other.size;
        let across = end.y.min(far.y) - tile.pos.y.max(other.pos.y);
        let along = end.x.min(far.x) - tile.pos.x.max(other.pos.x);
        let mut edge = |side: usize, overlap: f64, d: f64, first: f64, last: f64| {
            if overlap > 0. && near(d) {
                shared[side] += overlap;
                room[side] = room[side].min(first);
                let next = (side + 1) % 4;
                room[next] = room[next].min(last);
            }
        };
        edge(
            0,
            along,
            tile.pos.y - far.y,
            other.pos.x - tile.pos.x,
            end.x - far.x,
        );
        edge(
            1,
            across,
            other.pos.x - end.x,
            other.pos.y - tile.pos.y,
            end.y - far.y,
        );
        edge(
            2,
            along,
            other.pos.y - end.y,
            end.x - far.x,
            other.pos.x - tile.pos.x,
        );
        edge(
            3,
            across,
            tile.pos.x - far.x,
            end.y - far.y,
            other.pos.y - tile.pos.y,
        );
    }
    let side = |a: f64, b: f64| {
        if a > b {
            -1.
        } else if b > 0. {
            1.
        } else {
            0.
        }
    };
    (
        room.map(|r| if r <= 1. { 0. } else { r }),
        dvec2(side(shared[3], shared[1]), side(shared[0], shared[2])),
    )
}

fn run_end(tile: Rect, down: bool, tiles: &[Rect]) -> f64 {
    let mut edge = tile.pos.y + if down { tile.size.y } else { 0. };
    loop {
        let previous = edge;
        for r in tiles {
            if (r.pos.x - tile.pos.x).abs() > 1. {
                continue;
            }
            let bottom = r.pos.y + r.size.y;
            if down && bottom > edge && near(r.pos.y - edge) {
                edge = bottom
            }
            if !down && r.pos.y < edge && near(edge - bottom) {
                edge = r.pos.y
            }
        }
        if edge == previous {
            return edge;
        }
    }
}

fn joins(tile: Rect, tiles: &[Rect], mut draw: impl FnMut(Rect, Vec2d)) {
    let end = tile.pos + tile.size;
    for other in tiles {
        let far = other.pos + other.size;
        if end.y.min(far.y) <= tile.pos.y.max(other.pos.y) {
            continue;
        }
        let (x, dx) = if near(other.pos.x - end.x) {
            (other.pos.x - HALF, -1.)
        } else if near(tile.pos.x - far.x) {
            (far.x + HALF, 1.)
        } else {
            continue;
        };
        for down in [false, true] {
            let (y, dy) = if down && end.y < far.y - 1. {
                (end.y, 1.)
            } else if !down && tile.pos.y > other.pos.y + 1. {
                (tile.pos.y, -1.)
            } else {
                continue;
            };
            let r = (RADIUS + HALF)
                .min(tile.size.x)
                .min((run_end(*other, down, tiles) - y).abs());
            let center = dvec2((dx + 1.) / 2., (dy + 1.) / 2.);
            draw(
                rect(
                    dvec2(x + (center.x - 1.) * r, y + dy * HALF + (center.y - 1.) * r),
                    r,
                    r,
                ),
                center,
            )
        }
    }
}

fn curve(t: f64, duration: f64, y2: f64) -> f64 {
    tween::Easing::CubicBezier {
        x1: 0.3,
        y1: 0.7,
        x2: 0.2,
        y2,
    }
    .map((t / duration).clamp(0., 1.))
}

fn scaled(r: Rect, origin: Vec2d, progress: f64) -> Rect {
    let scale = dvec2(
        if origin.x != 0. || origin.y == 0. {
            progress
        } else {
            1.
        },
        if origin.y != 0. || origin.x == 0. {
            progress
        } else {
            1.
        },
    );
    let size = r.size * scale;
    Rect {
        pos: r.pos + (r.size - size) * (origin + dvec2(1., 1.)) * 0.5,
        size,
    }
}

impl Gallery {
    pub(in crate::app) fn draw_selection_layer(&mut self, cx: &mut Cx2d, visible: &[Tile]) {
        if self.selection.ids.is_empty() && self.selection.flows.is_empty() {
            return;
        }
        let visible: Vec<_> = visible
            .iter()
            .map(|t| {
                (
                    rect(
                        self.viewport.pos + dvec2(t.x, t.y - self.grid_scroll),
                        t.width,
                        t.height,
                    ),
                    self.files[t.index].id.clone(),
                )
            })
            .collect();
        let mut selection = std::mem::take(&mut self.selection);
        self.draw_selected_tiles(cx, &visible, &mut selection);
        self.selection = selection;
    }

    pub(in crate::app) fn draw_selected_tiles(
        &mut self,
        cx: &mut Cx2d,
        visible: &[(Rect, String)],
        selection: &mut Selection,
    ) {
        let now = Instant::now();
        if tween::tween_ticker_ref(cx).reduced_motion {
            selection.flows.clear()
        }
        selection
            .flows
            .retain(|_, t| now.duration_since(*t).as_secs_f64() < FLOW);
        if selection.ids.is_empty() && selection.flows.is_empty() {
            return;
        }
        if !selection.flows.is_empty() {
            selection.frame = cx.new_next_frame()
        }
        let viewport = self.viewport;
        cx.begin_turtle(
            Walk {
                abs_pos: Some(viewport.pos - dvec2(GROW, GROW)),
                width: Size::Fixed(viewport.size.x.max(0.) + 2. * GROW),
                height: Size::Fixed(viewport.size.y.max(0.) + 2. * GROW),
                ..Default::default()
            },
            Layout::default(),
        );
        let mut tiles = Vec::new();
        let mut cuts = Vec::new();
        let mut amounts = Vec::new();
        for &(r, ref id) in visible {
            let selected = selection.ids.contains(id);
            if let Some(t) = selection.flows.get(id) {
                let amount = curve(now.duration_since(*t).as_secs_f64(), FLOW, 1.);
                amounts.push(if selected { amount } else { 1. - amount });
            } else if selected {
                amounts.push(1.)
            } else {
                cuts.push(r);
                continue;
            }
            tiles.push(r);
        }
        let colors = self.palette();
        let accent = Vec4f::from_u32(colors.primary);
        for shape in [&mut self.outline, &mut self.fillet] {
            shape.draw_vars.set_dyn_instance(
                cx,
                id!(accent),
                &[accent.x, accent.y, accent.z, accent.w],
            );
        }
        for (&tile, progress) in tiles.iter().zip(amounts) {
            let (room, origin) = corners(tile, &tiles);
            let outline = Rect {
                pos: tile.pos - dvec2(GROW, GROW),
                size: tile.size + dvec2(2. * GROW, 2. * GROW),
            };
            let [tl, tr, br, bl] = room.map(|r| (r * 0.5 * progress) as f32);
            self.outline.color = vec4f(tl, tr, br, bl);
            self.outline.draw_abs(cx, scaled(outline, origin, progress));
            joins(tile, &tiles, |r, center| {
                self.fillet.color = vec4f(center.x as f32, center.y as f32, 0., 1.);
                self.fillet
                    .draw_abs(cx, scaled(r, dvec2(1., 1.) - center * 2., progress));
            });
        }
        let previous = self.menu_surface.color;
        self.menu_surface.color = Vec4f::from_u32(colors.page);
        for r in cuts {
            self.menu_surface.draw_abs(
                cx,
                Rect {
                    pos: r.pos - dvec2(HALF, HALF),
                    size: r.size + dvec2(GAP, GAP),
                },
            );
        }
        self.menu_surface.color = previous;
        cx.end_turtle();
    }
}

impl Selection {
    pub(in crate::app) fn check_scale(&self, id: &str) -> f64 {
        self.flows.get(id).map_or(1., |t| {
            0.4 + 0.6 * curve(t.elapsed().as_secs_f64(), 0.22, 1.3)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tile(x: f64, y: f64, h: f64) -> Rect {
        rect(dvec2(x, y), 100., h)
    }
    #[test]
    fn shorter_neighbors_limit_curves_on_each_side() {
        let center = tile(108., 108., 100.);
        let left = tile(0., 116., 80.);
        let right = tile(216., 108., 100.);
        assert_eq!(
            corners(center, &[left, right]),
            ([8., 0., 0., 12.], dvec2(1., 0.))
        );
        assert_eq!(
            corners(center, &[tile(108., 0., 100.), tile(108., 216., 100.)]),
            ([0.; 4], dvec2(0., 1.))
        );
        assert_eq!(
            corners(center, &[tile(0., 216., 100.)]),
            ([20.5; 4], dvec2(0., 0.))
        );
    }
    #[test]
    fn joins_follow_the_stack_and_mirror_across_columns() {
        let a = tile(108., 30., 70.);
        let tiles = [
            a,
            tile(0., 20., 85.),
            tile(0., 113., 80.),
            tile(216., 0., 200.),
        ];
        let mut arcs = Vec::new();
        joins(a, &tiles, |r, c| arcs.push((r.size.x, c)));
        assert_eq!(
            arcs,
            [
                (10., dvec2(1., 0.)),
                (20., dvec2(1., 1.)),
                (20., dvec2(0., 0.)),
                (20., dvec2(0., 1.))
            ]
        );
        assert_eq!(
            scaled(a, dvec2(1., 0.), 0.5),
            rect(dvec2(158., 30.), 50., 70.)
        );
        assert_eq!(curve(FLOW, FLOW, 1.), 1.);
    }
}

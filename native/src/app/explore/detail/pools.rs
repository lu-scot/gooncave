use super::description::next_section;
use super::*;
use gooncave_core::ExplorePoolNavigator;

const EDGE: f64 = 7.;
const GAP: f64 = 8.;
const ROW_HEIGHT: f64 = 46.;
const STEP_HEIGHT: f64 = ROW_HEIGHT - 2. * EDGE;
const ICON: f64 = 16.;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::app) enum PoolAction {
    Open(usize),
    Previous(usize),
    Next(usize),
}

#[derive(Default)]
pub(in crate::app) struct Pools {
    pub(in crate::app) items: Vec<ExplorePoolNavigator>,
    pub(in crate::app) busy: bool,
    targets: Vec<(Rect, PoolAction)>,
}

impl Pools {
    pub(in crate::app) fn tap(&self, start: Vec2d, end: Vec2d) -> Option<PoolAction> {
        if (end - start).length() >= AXIS_THRESHOLD {
            return None;
        }
        self.targets.iter().find_map(|(bounds, action)| {
            let inside = |point: Vec2d| {
                (bounds.pos.x..bounds.pos.x + bounds.size.x).contains(&point.x)
                    && (bounds.pos.y..bounds.pos.y + bounds.size.y).contains(&point.y)
            };
            (inside(start) && inside(end)).then_some(*action)
        })
    }

    pub(in crate::app) fn draw(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        mut y: f64,
        width: f64,
    ) -> f64 {
        self.targets.clear();
        if self.items.is_empty() || width <= 2. * (EDGE + GAP) {
            return y;
        }
        let prev_width = tags::measure(cx, &mut g.info_value, "Prev") + 44.;
        let next_width = tags::measure(cx, &mut g.info_value, "Next") + 44.;
        let show_label = width >= prev_width + next_width + 92.;
        let (prev_width, next_width) = if show_label {
            (prev_width, next_width)
        } else {
            let width = ((width - 2. * (EDGE + GAP)) / 3.).min(STEP_HEIGHT);
            (width, width)
        };
        let capsule = g.capsule.color;
        let value = g.info_value.color;
        let name = g.empty_text.color;
        for (index, pool) in self.items.iter().enumerate() {
            let row = within(dvec2(left, y), width, ROW_HEIGHT);
            let colors = g.palette();
            draw_bordered(g, cx, row, colors.outline, colors.section);
            let prev = within(row.pos + dvec2(EDGE, EDGE), prev_width, STEP_HEIGHT);
            let next = within(
                row.pos + dvec2(width - EDGE - next_width, EDGE),
                next_width,
                STEP_HEIGHT,
            );
            let middle = within(
                prev.pos + dvec2(prev_width + GAP, 0.),
                next.pos.x - prev.pos.x - prev_width - 2. * GAP,
                STEP_HEIGHT,
            );
            let rows = [
                (prev, PoolAction::Previous(index), pool.prev_id.is_some()),
                (next, PoolAction::Next(index), pool.next_id.is_some()),
            ];
            for (bounds, action, available) in rows {
                let enabled = available && !self.busy;
                let previous = matches!(action, PoolAction::Previous(_));
                draw_step(g, cx, bounds, previous, enabled, show_label);
                if enabled {
                    self.targets.push((bounds, action));
                }
            }
            draw_name(g, cx, middle, pool);
            self.targets.push((middle, PoolAction::Open(index)));
            y += ROW_HEIGHT + GAP;
        }
        g.capsule.color = capsule;
        g.info_value.color = value;
        g.empty_text.color = name;
        next_section(g, cx, left, y - GAP + 16., width)
    }
}

fn draw_bordered(g: &mut Gallery, cx: &mut Cx2d, bounds: Rect, border: u32, fill: u32) {
    g.capsule.color = Vec4f::from_u32(border);
    g.capsule.draw_abs(cx, bounds);
    g.capsule.color = Vec4f::from_u32(fill);
    g.capsule.draw_abs(
        cx,
        within(
            bounds.pos + dvec2(1., 1.),
            bounds.size.x - 2.,
            bounds.size.y - 2.,
        ),
    );
}

/// The color a control at 40% opacity shows over an opaque `base`.
fn faded(color: u32, base: u32) -> u32 {
    let channel = |shift: u32| {
        let (top, under) = ((color >> shift) & 0xff, (base >> shift) & 0xff);
        ((top * 2 + under * 3) / 5) << shift
    };
    channel(24) | channel(16) | channel(8) | 0xff
}

fn draw_step(
    g: &mut Gallery,
    cx: &mut Cx2d,
    bounds: Rect,
    previous: bool,
    enabled: bool,
    show_label: bool,
) {
    let colors = g.palette();
    let shade = |color| {
        if enabled {
            color
        } else {
            faded(color, colors.section)
        }
    };
    let ink = shade(colors.foreground);
    draw_bordered(
        g,
        cx,
        bounds,
        shade(colors.button),
        shade(colors.background),
    );
    let (label, icon) = if previous {
        ("Prev", &mut g.back_icon)
    } else {
        ("Next", &mut g.account_next_icon)
    };
    let x = if !show_label {
        ((bounds.size.x - ICON) * 0.5).max(0.)
    } else if previous {
        11.
    } else {
        bounds.size.x - ICON - 11.
    };
    chrome::glyph(
        cx,
        icon,
        bounds.pos + dvec2(x, (STEP_HEIGHT - ICON) * 0.5),
        ICON.min(bounds.size.x),
        ink,
    );
    if show_label {
        let x = if previous { 29. } else { 15. };
        g.info_value.color = Vec4f::from_u32(ink);
        g.info_value.draw_abs(cx, bounds.pos + dvec2(x, 7.), label);
    }
}

fn draw_name(g: &mut Gallery, cx: &mut Cx2d, bounds: Rect, pool: &ExplorePoolNavigator) {
    let count = format!("{} / {}", pool.position, pool.post_count);
    let count_width = tags::measure(cx, &mut g.info_value, &count);
    let width = (bounds.size.x - 16.).max(0.);
    let name_width = (width - count_width - GAP).max(0.);
    let (name, name_width) = if name_width >= tags::measure(cx, &mut g.empty_text, "…") {
        chrome::fit_label(&pool.name, name_width, |label| {
            tags::measure(cx, &mut g.empty_text, label)
        })
    } else {
        (String::new(), 0.)
    };
    if count_width > width {
        return;
    }
    let gap = if name_width > 0. { GAP } else { 0. };
    let x = (bounds.size.x - name_width - gap - count_width) * 0.5;
    g.empty_text.color = Vec4f::from_u32(g.palette().accent_link);
    g.empty_text.draw_abs(cx, bounds.pos + dvec2(x, 6.), &name);
    g.info_value.color = Vec4f::from_u32(g.palette().muted_foreground);
    g.info_value
        .draw_abs(cx, bounds.pos + dvec2(x + name_width + gap, 7.), &count);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disabled_step_keeps_two_fifths_of_its_color() {
        assert_eq!(faded(0xffffffff, 0x000000ff), 0x666666ff);
        assert_eq!(faded(0x000000ff, 0xffffffff), 0x999999ff);
        assert_eq!(faded(0x1a1a1aff, 0x1a1a1aff), 0x1a1a1aff);
    }

    #[test]
    fn tapping_a_pool_action_requires_the_same_target_at_both_ends() {
        let bounds = |x| within(dvec2(x, 0.), 30., 30.);
        let pools = Pools {
            targets: vec![
                (bounds(0.), PoolAction::Open(0)),
                (bounds(30.), PoolAction::Next(0)),
            ],
            ..Default::default()
        };
        assert_eq!(
            pools.tap(dvec2(5., 5.), dvec2(5., 5.)),
            Some(PoolAction::Open(0))
        );
        assert_eq!(pools.tap(dvec2(29., 5.), dvec2(30., 5.)), None);
        assert_eq!(
            pools.tap(dvec2(30., 5.), dvec2(30., 5.)),
            Some(PoolAction::Next(0))
        );
        assert_eq!(pools.tap(dvec2(30., 30.), dvec2(30., 30.)), None);
        assert_eq!(
            pools.tap(dvec2(32., 5.), dvec2(32., 5.)),
            Some(PoolAction::Next(0))
        );
        assert_eq!(pools.tap(dvec2(32., 5.), dvec2(58., 5.)), None);
    }
}

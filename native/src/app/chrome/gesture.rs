use super::{lens, menu_width, Chrome, Panel, WIDE};
use crate::viewer::AXIS_THRESHOLD;
use makepad_widgets::*;
use std::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Layer {
    Drawer,
    Search,
}

#[derive(Clone, Copy)]
struct Drag {
    layer: Layer,
    closing: bool,
    started: f64,
    size: f64,
    origin: f64,
    from: f64,
    claimed: bool,
}

impl Drag {
    fn travel(self, delta: Vec2d) -> (f64, f64) {
        let (along, across) = match self.layer {
            Layer::Drawer => (delta.x, delta.y.abs() * 2.),
            Layer::Search => (-delta.y, delta.x.abs()),
        };
        (if self.closing { -along } else { along }, across)
    }

    fn direction(self) -> f64 {
        if self.closing {
            -1.
        } else {
            1.
        }
    }
}

struct Glide {
    layer: Layer,
    started: Instant,
    from: f64,
    to: f64,
}

impl Glide {
    fn at(&self, elapsed: f64) -> f64 {
        let tapped = self.from == 1. && self.to == 0.;
        let duration = if tapped {
            0.2
        } else {
            (0.28 * (self.from - self.to).abs()).max(0.12)
        };
        if elapsed >= duration {
            return self.to;
        }
        let curve = if tapped {
            tween::Easing::CubicBezier {
                x1: 0.32,
                y1: 0.,
                x2: 0.67,
                y2: 0.,
            }
        } else {
            tween::Easing::CubicBezier {
                x1: 0.16,
                y1: 1.,
                x2: 0.3,
                y2: 1.,
            }
        };
        self.from + (self.to - self.from) * curve.map(elapsed / duration)
    }
}

#[derive(Default)]
pub(super) struct Motion {
    drag: Option<Drag>,
    glide: Option<Glide>,
    layer: Option<Layer>,
    progress: f64,
    frame: NextFrame,
}

impl Motion {
    pub(super) fn settled(&self) -> bool {
        self.glide.is_none() && !self.drag.is_some_and(|d| d.claimed)
    }
}

impl Chrome {
    fn shown(&self, layer: Layer) -> f64 {
        if self.motion.layer == Some(layer) {
            self.motion.progress
        } else {
            f64::from(match layer {
                Layer::Drawer => self.drawer,
                Layer::Search => self.filters,
            })
        }
    }

    pub(in crate::app) fn drawer_progress(&self) -> f64 {
        self.shown(Layer::Drawer)
    }
    pub(super) fn search_progress(&self) -> f64 {
        self.shown(Layer::Search)
    }

    pub(in crate::app) fn panel(&self, frame: Rect) -> Panel {
        let mut panel = Panel::new(frame, self.actions);
        let shift = (1. - self.search_progress()) * panel.bounds.size.y;
        panel.input.pos.y += shift;
        panel.bounds.pos.y += shift;
        panel
    }

    pub(in crate::app) fn showing_search(&self) -> bool {
        self.filters || self.search_progress() > 0.
    }

    pub(in crate::app) fn start_drag(&mut self, frame: Rect, start: Vec2d, time: f64) {
        let layer = if self.showing_search() || lens(frame).contains(start) && !self.drawer {
            Layer::Search
        } else if frame.size.x < WIDE {
            Layer::Drawer
        } else {
            return;
        };
        let (closing, size) = match layer {
            Layer::Drawer => (self.drawer, menu_width(frame.size.x)),
            Layer::Search => (self.filters, Panel::new(frame, self.actions).bounds.size.y),
        };
        if size > 0. {
            self.motion.drag = Some(Drag {
                layer,
                closing,
                size,
                started: time,
                origin: 0.,
                from: 0.,
                claimed: false,
            });
        }
    }

    pub(in crate::app) fn drag(&mut self, delta: Vec2d, time: f64) -> bool {
        let Some(mut drag) = self.motion.drag else {
            return false;
        };
        let (along, across) = drag.travel(delta);
        if !drag.claimed {
            let cross = if drag.layer == Layer::Drawer {
                delta.y.abs()
            } else {
                delta.x.abs()
            };
            if along < -AXIS_THRESHOLD || cross > AXIS_THRESHOLD && along < across {
                self.motion.drag = None;
                return false;
            }
            if along < AXIS_THRESHOLD || along < across {
                return self.drawer || self.filters || drag.layer == Layer::Search;
            }
            drag.claimed = true;
            drag.from = self.shown(drag.layer);
            if drag.layer == Layer::Search {
                drag.origin = along;
                drag.started = time;
            }
            self.motion.glide = None;
            self.motion.layer = Some(drag.layer);
            self.motion.drag = Some(drag);
        }
        self.motion.progress =
            (drag.from + drag.direction() * (along - drag.origin) / drag.size).clamp(0., 1.);
        true
    }

    pub(in crate::app) fn end_drag(&mut self, time: Option<f64>) -> bool {
        let Some(drag) = self.motion.drag.take().filter(|d| d.claimed) else {
            return false;
        };
        let travel = (self.motion.progress - drag.from) * drag.size * drag.direction();
        let commit = time.is_some_and(|t| {
            travel >= drag.size * 0.35
                || travel >= 30. && travel / (t - drag.started).max(0.001) >= 500.
        });
        let open = commit != drag.closing;
        self.drawer = open && drag.layer == Layer::Drawer;
        self.filters = open && drag.layer == Layer::Search;
        self.focus = None;
        true
    }

    pub(in crate::app) fn animate(&mut self, cx: &mut Cx, event: &Event, frame: Rect) -> bool {
        if frame.size.x >= WIDE && (self.motion.layer == Some(Layer::Drawer) || self.drawer) {
            self.drawer = false;
            self.motion = Motion::default();
            self.focus = None;
            return true;
        }
        if self.motion.drag.is_some_and(|d| d.claimed) {
            return false;
        }
        let target = if self.filters {
            Some(Layer::Search)
        } else if self.drawer {
            Some(Layer::Drawer)
        } else {
            None
        };
        let Some(layer) = target.or(self.motion.layer) else {
            return false;
        };
        let to = f64::from(target.is_some());
        if self.motion.layer != Some(layer) {
            self.motion.layer = Some(layer);
            self.motion.progress = 0.;
            self.motion.glide = None;
        }
        if self.motion.progress == to {
            self.motion.glide = None;
            self.motion.layer = target;
            return false;
        }
        let start = self
            .motion
            .glide
            .as_ref()
            .is_none_or(|g| g.layer != layer || g.to != to);
        if start {
            self.motion.glide = Some(Glide {
                layer,
                started: Instant::now(),
                from: self.motion.progress,
                to,
            });
        } else if self.motion.frame.is_event(event).is_none() {
            return false;
        }
        let glide = self.motion.glide.as_ref().unwrap();
        self.motion.progress = if tween::tween_ticker_ref(cx).reduced_motion {
            to
        } else {
            glide.at(glide.started.elapsed().as_secs_f64())
        };
        if self.motion.progress != to {
            self.motion.frame = cx.new_next_frame();
        } else {
            self.motion.glide = None;
            self.motion.layer = target;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn phone() -> Rect {
        super::super::rect(dvec2(0., 0.), 390., 844.)
    }
    #[test]
    fn diagonal_scroll_cannot_turn_into_a_drawer_drag() {
        let mut c = Chrome::default();
        c.start_drag(phone(), dvec2(120., 120.), 0.);
        assert!(!c.drag(dvec2(18., 10.), 0.1));
        assert!(!c.drag(dvec2(160., 20.), 0.4));
        assert!(!c.end_drag(Some(0.5)));
        assert!(!c.drawer);
    }
    #[test]
    fn drawer_commits_by_distance_or_velocity_and_cancel_restores_it() {
        for (x, t, open) in [
            (29., 0.04, false),
            (32., 0.05, true),
            (80., 0.5, false),
            (90., 0.5, true),
        ] {
            let mut c = Chrome::default();
            c.start_drag(phone(), dvec2(120., 120.), 0.);
            assert!(c.drag(dvec2(x, 0.), t));
            assert_eq!(c.drawer_progress(), x / 256.);
            assert!(c.end_drag(Some(t)));
            assert_eq!(c.drawer, open);
        }
        let mut c = Chrome {
            drawer: true,
            ..Default::default()
        };
        c.start_drag(phone(), dvec2(200., 120.), 0.);
        assert!(c.drag(dvec2(-200., 0.), 0.4));
        assert!(c.end_drag(None));
        assert!(c.drawer);
    }
    #[test]
    fn lens_drag_starts_at_claim_and_clamps_to_panel() {
        let mut c = Chrome::default();
        let frame = phone();
        c.start_drag(frame, lens(frame).pos + dvec2(30., 30.), 0.);
        assert!(c.drag(dvec2(0., -15.), 0.2));
        assert_eq!(c.search_progress(), 0.);
        c.drag(dvec2(0., -75.), 0.25);
        assert_eq!(c.panel(frame).bounds.pos.y, 784.);
        c.drag(dvec2(0., -700.), 0.4);
        assert_eq!(c.search_progress(), 1.);
        c.end_drag(Some(0.5));
        assert!(c.filters);
    }
    #[test]
    fn glide_returns_to_the_exact_endpoint() {
        let mut g = Glide {
            layer: Layer::Drawer,
            from: 1.,
            to: 0.,
            started: Instant::now(),
        };
        assert!(g.at(0.1) > 0.5);
        assert_eq!(g.at(0.2), 0.);
        g.from = 0.8;
        g.to = 1.;
        assert!(g.at(0.06) > 0.9);
        assert_eq!(g.at(0.12), 1.);
    }
}

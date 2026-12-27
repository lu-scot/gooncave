use super::*;

const GUTTER: f64 = 15.;
const INSET: f64 = 3.;
const TRACK_END: f64 = 18.;

pub(in crate::app) fn gutter(width: f64, height: f64, overflow: f64) -> f64 {
    if !cfg!(target_os = "android")
        && !cfg!(target_os = "ios")
        && width >= 768.
        && overflow > 0.
        && height > 2. * TRACK_END + GUTTER
    {
        GUTTER
    } else {
        0.
    }
}

pub(in crate::app) struct Track {
    frame: Rect,
    overflow: f64,
    thumb: Rect,
}

impl Track {
    pub(in crate::app) fn new(
        frame: Rect,
        window_width: f64,
        overflow: f64,
        scroll: f64,
    ) -> Option<Self> {
        if gutter(window_width, frame.size.y, overflow) == 0. {
            return None;
        }
        let track = frame.size.y - 2. * TRACK_END;
        let size = (track * frame.size.y / (frame.size.y + overflow)).max(GUTTER);
        let thumb = within(
            frame.pos
                + dvec2(
                    frame.size.x - GUTTER + INSET,
                    TRACK_END + (track - size) * scroll / overflow,
                ),
            GUTTER - 2. * INSET,
            size,
        );
        Some(Self {
            frame,
            overflow,
            thumb,
        })
    }

    pub(in crate::app) fn contains(&self, point: Vec2d) -> bool {
        self.frame.contains(point) && point.x >= self.frame.pos.x + self.frame.size.x - GUTTER
    }

    pub(in crate::app) fn press(&self, point: Vec2d, scroll: &mut f64) -> Option<f64> {
        if point.y < self.thumb.pos.y {
            *scroll = (*scroll - self.frame.size.y).max(0.);
        } else if point.y > self.thumb.pos.y + self.thumb.size.y {
            *scroll = (*scroll + self.frame.size.y).min(self.overflow);
        } else {
            return Some(point.y - self.thumb.pos.y);
        }
        None
    }

    pub(in crate::app) fn scroll_at(&self, top: f64) -> Option<f64> {
        let travel = self.frame.size.y - 2. * TRACK_END - self.thumb.size.y;
        (travel > 0.)
            .then(|| ((top - self.frame.pos.y - TRACK_END) / travel).clamp(0., 1.) * self.overflow)
    }

    pub(in crate::app) fn draw(
        &self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        hot: bool,
        hover: Option<Vec2d>,
    ) {
        let hot = hot || hover.is_some_and(|p| self.thumb.contains(p));
        g.capsule.color = Vec4f::from_u32(if hot { 0x555555ff } else { 0x2e2e2eff });
        g.capsule.draw_abs(cx, self.thumb);
    }
}

impl Detail {
    pub(super) fn gutter(&self, frame: Rect) -> f64 {
        if self.fullscreen {
            0.
        } else {
            gutter(frame.size.x, frame.size.y, self.overflow)
        }
    }

    pub(super) fn more_bounds(&self, frame: Rect) -> Rect {
        let mut more = menu::more_bounds(frame);
        more.pos.x -= self.gutter(frame);
        more
    }

    fn track(&self, frame: Rect) -> Option<Track> {
        (!self.fullscreen)
            .then(|| Track::new(frame, frame.size.x, self.overflow, self.scroll))
            .flatten()
    }

    pub(super) fn start_scrollbar(&mut self, frame: Rect, point: Vec2d) {
        let Some(track) = self.track(frame).filter(|track| track.contains(point)) else {
            return;
        };
        self.gestures.scrolled = true;
        self.gestures.thumb_offset = track.press(point, &mut self.scroll);
    }

    pub(super) fn drag_scrollbar(&mut self, frame: Rect, top: f64) {
        if let Some(scroll) = self.track(frame).and_then(|track| track.scroll_at(top)) {
            self.scroll = scroll;
        }
    }

    pub(super) fn draw_scrollbar(&self, g: &mut Gallery, cx: &mut Cx2d, frame: Rect) {
        if let Some(track) = self.track(frame) {
            track.draw(g, cx, self.gestures.thumb_offset.is_some(), self.hover);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    #[test]
    fn track_uses_full_window_breakpoint_and_drag_reaches_both_ends() {
        let frame = within(dvec2(248., 0.), 776., 768.);
        assert!(Track::new(frame, 1024., 0., 0.).is_none());
        assert!(Track::new(frame, 390., 150., 0.).is_none());
        let track = Track::new(frame, 1024., 150., 0.).unwrap();
        assert_eq!(track.thumb.pos, dvec2(1012., 18.));
        assert_eq!(track.scroll_at(0.), Some(0.));
        assert_eq!(track.scroll_at(760.), Some(150.));
    }
}

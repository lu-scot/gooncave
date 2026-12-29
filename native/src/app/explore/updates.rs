use super::*;

const CHECK_SECONDS: f64 = 30.;

#[derive(Default)]
pub(super) struct Updates {
    timer: Option<Timer>,
    paused: bool,
    after: Option<i64>,
    count: usize,
    pub(super) button: Option<Rect>,
}

impl Updates {
    pub(super) fn clear(&mut self, cx: &mut Cx) {
        if let Some(timer) = self.timer.take() {
            cx.stop_timer(timer);
        }
        self.after = None;
        self.count = 0;
        self.button = None;
    }

    pub(super) fn start(&mut self, cx: &mut Cx, after: Option<i64>) {
        if self.after.is_none() {
            self.after = after;
        }
        if self.timer.is_none() && self.after.is_some() && !self.paused {
            self.timer = Some(cx.start_interval(CHECK_SECONDS));
        }
    }

    pub(super) fn receive(&mut self, result: Result<usize, String>) {
        match result {
            Ok(count) => self.count = count,
            Err(error) => eprintln!("[developer] Cannot count new subscription posts: {error}"),
        }
    }
}

impl Gallery {
    pub(in crate::app) fn subscription_event(&mut self, cx: &mut Cx, event: &Event) {
        if self.explore_progress_event(cx, event) {
            return;
        }
        let s = &mut self.explore;
        if !s.open || !s.subscriptions() {
            return;
        }
        let updates = &mut s.updates;
        match event {
            Event::Pause => {
                updates.paused = true;
                if let Some(timer) = updates.timer.take() {
                    cx.stop_timer(timer);
                }
                return;
            }
            Event::Resume => {
                updates.paused = false;
                updates.start(cx, None);
            }
            Event::Timer(_) if updates.timer.is_some_and(|t| t.is_event(event).is_some()) => {}
            _ => return,
        }
        let Some(after) = updates.after else {
            return;
        };
        let req = Request::SubscriptionCount(
            s.generation,
            crate::explore::feed_sites(&s.query, &s.sites),
            after,
            s.unread && !s.tracking_off,
        );
        self.request(cx, req);
    }

    pub(super) fn draw_subscription_updates(&mut self, cx: &mut Cx2d, rect: Rect, frame: Rect) {
        self.explore.updates.button = None;
        let count = self.explore.updates.count;
        if count == 0 || self.explore.editing || self.chrome.drawer {
            return;
        }
        let label = format!("Show {count} new post{}", if count == 1 { "" } else { "s" });
        let width = (self
            .chip_text
            .layout(cx, 0., 0., None, false, Align::default(), &label)
            .size_in_lpxs
            .width as f64
            + 54.)
            .min(rect.size.x);
        let pos = dvec2(
            rect.pos.x + (rect.size.x - width) * 0.5,
            rect.pos.y.max(frame.pos.y + 52.),
        );
        let button = Rect {
            pos,
            size: dvec2(width, 36.),
        };
        let colors = self.palette();
        self.pill(cx, button, colors.primary);
        chrome::glyph(
            cx,
            &mut self.new_posts_icon,
            pos + dvec2(16., 10.),
            16.,
            colors.primary_foreground,
        );
        let color = self.chip_text.color;
        self.chip_text.color = Vec4f::from_u32(colors.primary_foreground);
        self.chip_text.draw_abs(cx, pos + dvec2(38., 9.), &label);
        self.chip_text.color = color;
        self.explore.updates.button = Some(button);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn count_refresh_retains_the_offer_on_failure_and_clears_on_zero() {
        let mut updates = Updates::default();
        updates.receive(Ok(3));
        updates.receive(Err("offline".into()));
        assert_eq!(updates.count, 3);
        updates.receive(Ok(0));
        assert_eq!(updates.count, 0);
    }
}

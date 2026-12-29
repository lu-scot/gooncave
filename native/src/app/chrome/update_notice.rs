use super::*;

pub(super) const HEIGHT: f64 = 116.;

impl Gallery {
    pub(in crate::app) fn draw_notice_card(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        colors: crate::appearance::Palette,
    ) {
        self.sheet.color = Vec4f::from_u32(colors.outline);
        self.sheet.draw_abs(cx, bounds);
        self.sheet.color = Vec4f::from_u32(colors.background);
        self.sheet.draw_abs(
            cx,
            rect(
                bounds.pos + dvec2(1., 1.),
                bounds.size.x - 2.,
                bounds.size.y - 2.,
            ),
        );
    }

    pub(in crate::app) fn draw_update_dot(&mut self, cx: &mut Cx2d, pos: Vec2d, color: u32) {
        if self.settings.update.offer().is_some() {
            self.pill(cx, rect(pos, 8., 8.), color);
        }
    }

    pub(super) fn draw_update_notice(&mut self, cx: &mut Cx2d, bounds: Rect, clip_top: f64) {
        let Some(version) = self.settings.update.notice() else {
            return;
        };
        let title = format!("{} is out", version.trim_start_matches('v'));
        let current = self
            .settings
            .update
            .checked
            .as_ref()
            .map(|u| format!("You have {}", u.current))
            .unwrap_or_default();
        let colors = self.palette();
        self.draw_notice_card(cx, bounds, colors);
        self.bar_text.color = Vec4f::from_u32(colors.foreground);
        self.bar_text
            .draw_abs(cx, bounds.pos + dvec2(16., 12.), &title);
        self.nav_text.color = Vec4f::from_u32(colors.muted_foreground);
        self.nav_text
            .draw_abs(cx, bounds.pos + dvec2(16., 40.), &current);
        let close = rect(bounds.pos + dvec2(bounds.size.x - 42., 0.), 42., 38.);
        chrome_close(cx, &mut self.close_icon, close, colors.muted_foreground);
        let open = rect(bounds.pos + dvec2(16., 68.), 104., 34.);
        self.pill(cx, open, colors.primary);
        self.nav_text.color = Vec4f::from_u32(colors.primary_foreground);
        let label = "What's new";
        let width = self
            .nav_text
            .layout(cx, 0., 0., None, false, Align::default(), label)
            .size_in_lpxs
            .width as f64;
        self.nav_text
            .draw_abs(cx, open.pos + dvec2((open.size.x - width) / 2., 8.), label);
        let clipped = |r: Rect| {
            let top = r.pos.y.max(clip_top);
            rect(
                dvec2(r.pos.x, top),
                r.size.x,
                (r.pos.y + r.size.y - top).max(0.),
            )
        };
        self.chrome.update_targets = Some((clipped(open), clipped(close)));
    }

    pub(in crate::app) fn update_notice_tap(&mut self, cx: &mut Cx, abs: Vec2d) -> bool {
        if self.chrome.filters || self.chrome.showing_search() {
            return false;
        }
        let Some((open, close)) = self.chrome.update_targets else {
            return false;
        };
        if close.contains(abs) {
            if let Some(version) = self.settings.update.notice().map(str::to_owned) {
                self.settings.update.closed = Some(version.clone());
                self.request(cx, Request::UpdateDismiss(version));
                self.area.redraw(cx);
            }
            true
        } else if open.contains(abs) {
            self.chrome.close_overlay(false);
            self.chrome.update = true;
            self.area.redraw(cx);
            true
        } else {
            false
        }
    }
}

fn chrome_close(cx: &mut Cx2d, icon: &mut DrawSvg, bounds: Rect, color: u32) {
    glyph(cx, icon, bounds.pos + dvec2(13., 11.), 16., color);
}

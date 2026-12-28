use super::*;

fn rect(pos: Vec2d, w: f64, h: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(w, h),
    }
}

impl Gallery {
    pub(in crate::app) fn draw_sources(&mut self, cx: &mut Cx2d, frame: Rect) {
        let Some(mut dialog) = self.detail.as_mut().and_then(|d| d.sources.take()) else {
            return;
        };
        let colors = self.palette();
        let width = (frame.size.x - 32.).clamp(1., 512.);
        let report = dialog.report.as_ref();
        let cards = report.map_or(&[][..], |r| r.cards.as_slice());
        let content = width - 48.;
        let mut lines = Vec::new();
        let next_scan = report.map(|r| {
            format!(
                "Next auto-scan: {}",
                data::next_scan(&r.next_search, chrono::Utc::now())
            )
        });
        if let Some(r) = report {
            for text in r
                .status
                .iter()
                .chain(next_scan.iter())
                .chain(r.error.iter())
            {
                let ink = if r.error.as_ref() == Some(text) {
                    colors.destructive
                } else {
                    colors.muted_foreground
                };
                for line in chrome::notice_lines(text, (content - 54.).max(1.), |s| {
                    tags::measure(cx, &mut self.info_value, s)
                }) {
                    lines.push((line, ink));
                }
            }
        }
        let card_height = if cards.is_empty() { 20. } else { 212. };
        let natural = card_height + 174. + lines.len().max(2) as f64 * 20.;
        let height = natural.min((frame.size.y - 32.).max(1.));
        dialog.bottom = natural - height;
        dialog.scroll = dialog.scroll.min(dialog.bottom);
        let panel = rect(
            frame.pos
                + dvec2(
                    (frame.size.x - width) * 0.5,
                    ((frame.size.y - height) * 0.5).max(0.),
                ),
            width,
            height,
        );
        dialog.panel = panel;
        dialog.targets.clear();
        self.surface.color = Vec4f::from_u32(0x00000080);
        self.surface.draw_abs(cx, frame);
        chrome::prompt::draw_panel(cx, &mut self.suggestion_surface, panel, colors);
        let x = panel.pos.x + 24.;
        cx.push_clip_rect(panel);
        let y = panel.pos.y - dialog.scroll;
        let old = (
            self.prompt_title.color,
            self.bar_text.color,
            self.info_value.color,
            self.counter.color,
        );
        let title_size = self.prompt_title.text_style.font_size;
        self.prompt_title.text_style.font_size = 21.;
        self.prompt_title.color = Vec4f::from_u32(colors.foreground);
        let title_width = tags::measure(cx, &mut self.prompt_title, "Sources");
        self.prompt_title.draw_abs(
            cx,
            dvec2(x + (content - title_width) * 0.5, y + 22.),
            "Sources",
        );
        let close = rect(dvec2(panel.pos.x + width - 48., y + 8.), 40., 40.);
        chrome::glyph(
            cx,
            &mut self.close_icon,
            close.pos + dvec2(11., 11.),
            18.,
            colors.muted_foreground,
        );
        dialog.targets.push((close, Action::Close));
        dialog.strip = rect(dvec2(panel.pos.x, y + 70.), width, card_height);
        dialog.limit = (cards.len() as f64 * 188. - 12. - content).max(0.);
        dialog.offset = dialog.offset.min(dialog.limit);
        cx.push_clip_rect(dialog.strip);
        self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
        if cards.is_empty() {
            let empty = if dialog.busy {
                "Loading…"
            } else if report.is_some_and(|r| !r.has_runs) {
                "No scan results yet."
            } else {
                "No high-confidence matches yet."
            };
            self.info_value.draw_abs(cx, dvec2(x, y + 78.), empty);
        }
        for (index, card) in cards.iter().enumerate() {
            let r = rect(
                dvec2(x + index as f64 * 188. - dialog.offset, y + 70.),
                176.,
                card_height,
            );
            let link = r;
            let copy = rect(r.pos + dvec2(128., 8.), 40., 40.);
            dialog.targets.push((copy, Action::Copy(index)));
            #[cfg(any(target_os = "android", target_os = "ios"))]
            let share = rect(r.pos + dvec2(82., 8.), 40., 40.);
            #[cfg(any(target_os = "android", target_os = "ios"))]
            dialog.targets.push((share, Action::Share(index)));
            dialog.targets.push((link, Action::Open(index)));
            if r.pos.x + r.size.x < panel.pos.x || r.pos.x > panel.pos.x + width {
                continue;
            }
            self.suggestion_surface.color = Vec4f::from_u32(colors.outline);
            self.suggestion_surface.draw_abs(cx, r);
            self.suggestion_surface.color = Vec4f::from_u32(colors.card);
            self.suggestion_surface
                .draw_abs(cx, rect(r.pos + dvec2(1., 1.), 174., card_height - 2.));
            cx.push_clip_rect(rect(r.pos + dvec2(1., 1.), 174., card_height - 2.));
            self.draw_account_logo(
                cx,
                &card.url,
                rect(r.pos + dvec2(-96., card_height * 0.42 - 128.), 256., 256.),
            );
            self.surface.color = Vec4f::from_u32((colors.card & 0xffffff00) | 0xeb);
            self.surface
                .draw_abs(cx, rect(r.pos + dvec2(0., 130.), 176., card_height - 130.));
            for (font, text, offset, ink) in [
                (
                    &mut self.counter,
                    card.kind.as_str(),
                    132.,
                    colors.muted_foreground,
                ),
                (
                    &mut self.bar_text,
                    card.site.as_str(),
                    154.,
                    colors.foreground,
                ),
                (
                    &mut self.info_value,
                    card.detail.as_str(),
                    178.,
                    colors.muted_foreground,
                ),
            ] {
                font.color = Vec4f::from_u32(ink);
                let (label, _) = chrome::fit_label(text, 158., |s| tags::measure(cx, font, s));
                font.draw_abs(cx, r.pos + dvec2(14., offset), &label);
            }
            self.pill(cx, copy, colors.primary);
            chrome::glyph(
                cx,
                &mut self.copy_icon,
                copy.pos + dvec2(11., 11.),
                18.,
                colors.primary_foreground,
            );
            #[cfg(any(target_os = "android", target_os = "ios"))]
            self.pill(cx, share, colors.primary);
            #[cfg(any(target_os = "android", target_os = "ios"))]
            chrome::glyph(
                cx,
                &mut self.explore_share_icon,
                share.pos + dvec2(11., 11.),
                18.,
                colors.primary_foreground,
            );
            cx.pop_clip_rect();
        }
        cx.pop_clip_rect();
        let save = rect(dvec2(x, y + card_height + 86.), content, 36.);
        self.pill(cx, save, colors.primary);
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let label = "Share file";
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let label = "Download file";
        let label_x = (content - tags::measure(cx, &mut self.bar_text, label) - 24.) * 0.5;
        #[cfg(any(target_os = "android", target_os = "ios"))]
        let icon = &mut self.explore_share_icon;
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let icon = &mut self.keep_icon;
        chrome::glyph(
            cx,
            icon,
            save.pos + dvec2(label_x, 10.),
            16.,
            colors.primary_foreground,
        );
        self.bar_text.color = Vec4f::from_u32(colors.primary_foreground);
        self.bar_text
            .draw_abs(cx, save.pos + dvec2(label_x + 24., 9.), label);
        dialog.targets.push((save, Action::Save));
        self.surface.color = Vec4f::from_u32(colors.outline);
        self.surface
            .draw_abs(cx, rect(save.pos + dvec2(0., 52.), content, 1.));
        let scan = rect(save.pos + dvec2(content - 40., 68.), 40., 40.);
        self.pill(cx, scan, colors.button);
        chrome::glyph(
            cx,
            &mut self.search_icon,
            scan.pos + dvec2(10., 10.),
            20.,
            if dialog.busy {
                colors.muted_foreground
            } else {
                colors.foreground
            },
        );
        if !dialog.busy {
            dialog.targets.push((scan, Action::Scan));
        }
        for (i, (line, ink)) in lines.iter().enumerate() {
            self.info_value.color = Vec4f::from_u32(*ink);
            self.info_value
                .draw_abs(cx, dvec2(x, scan.pos.y + 20. * i as f64), line);
        }
        if let Some((r, _)) = dialog
            .targets
            .iter()
            .find(|(_, a)| Some(*a) == dialog.focus)
        {
            self.focus_pill.draw_abs(cx, *r);
        }
        (
            self.prompt_title.color,
            self.bar_text.color,
            self.info_value.color,
            self.counter.color,
        ) = old;
        self.prompt_title.text_style.font_size = title_size;
        cx.pop_clip_rect();
        self.detail.as_mut().unwrap().sources = Some(dialog);
    }
}

use super::*;
use crate::app::{chrome, draw_thumbnail, tags};

const SWATCH: f64 = 48.;
const SWATCH_GAP: f64 = 12.;
pub(super) const SWATCH_STEP: f64 = SWATCH + SWATCH_GAP;
pub(super) const SWATCH_MARGIN: f64 = 6.;
const BUTTON_HEIGHT: f64 = 40.;
const BUTTON_GAP: f64 = 8.;
const STATISTICS: &str =
    "Share anonymous usage statistics to help us understand how many people use GoonCave and on which devices.";
const PRIVACY: &str = "Your searches, favorites, accounts and media are never shared.";
const NEXT: &str = "Connect your accounts to bring your favorites and subscriptions into GoonCave.";
const HELP: &str = concat!(
    "With your permission, GoonCave sends the UTC date and a daily installation code to Cloudflare. ",
    "Synced devices also send a matching daily code to count them together. ",
    "Individual reports are removed from the live database within 48 hours. ",
    "Cloudflare can restore earlier data for up to 7 days. Daily totals are kept. ",
    "Change your choice in Settings → Extra → Privacy."
);

pub(super) fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        pos: dvec2(x, y),
        size: dvec2(w, h),
    }
}

pub(super) fn inset(r: Rect, by: f64) -> Rect {
    rect(
        r.pos.x + by,
        r.pos.y + by,
        r.size.x - 2. * by,
        r.size.y - 2. * by,
    )
}

fn top(r: Rect) -> f64 {
    r.pos.y
}

fn right(r: Rect) -> f64 {
    r.pos.x + r.size.x
}

fn bottom(r: Rect) -> f64 {
    r.pos.y + r.size.y
}

#[derive(Clone, Copy)]
struct Spacing {
    narrow: bool,
    page: f64,
    panel: f64,
    gap: f64,
    icon: f64,
    heading: f64,
    body: f64,
    button: f64,
    button_top: f64,
}

impl Spacing {
    fn new(width: f64) -> Self {
        if width <= 832. {
            Self {
                narrow: true,
                page: 20.,
                panel: 18.,
                gap: 14.,
                icon: 50.,
                heading: 20.,
                body: 15.,
                button: 13.,
                button_top: 14.,
            }
        } else {
            Self {
                narrow: false,
                page: 36.,
                panel: 28.,
                gap: 18.,
                icon: 64.,
                heading: 22.,
                body: 16.,
                button: 14.,
                button_top: 22.,
            }
        }
    }

    fn max_width(self) -> f64 {
        if self.narrow {
            640.
        } else {
            ACCENTS.len() as f64 * SWATCH_STEP - SWATCH_GAP + 2. * (self.page + self.panel)
        }
    }

    fn heading_height(self) -> f64 {
        self.heading * 1.2
    }

    fn line_height(self) -> f64 {
        self.body * 1.5
    }
}

struct Plan<'a> {
    layout: Spacing,
    width: f64,
    panel_width: f64,
    header: f64,
    palette: f64,
    statistics: f64,
    next: f64,
    split_title: bool,
    stats_lines: Vec<&'a str>,
    privacy_lines: Vec<&'a str>,
    error_lines: Vec<&'a str>,
    next_lines: Vec<&'a str>,
    choice_widths: [f64; 2],
    next_widths: [f64; 2],
}

impl Plan<'_> {
    fn height(&self) -> f64 {
        let lower = if self.layout.narrow {
            self.statistics + self.layout.gap + self.next
        } else {
            self.statistics.max(self.next)
        };
        self.header + self.palette + 2. * self.layout.gap + lower
    }

    fn body_width(&self) -> f64 {
        (self.panel_width - 2. * self.layout.panel).max(1.)
    }
}

fn button_rects(x: f64, y: f64, room: f64, widths: [f64; 2]) -> [Rect; 2] {
    let fits = widths[0] + BUTTON_GAP + widths[1] <= room;
    [
        rect(x, y, widths[0].min(room), BUTTON_HEIGHT),
        rect(
            if fits { x + widths[0] + BUTTON_GAP } else { x },
            if fits {
                y
            } else {
                y + BUTTON_HEIGHT + BUTTON_GAP
            },
            widths[1].min(room),
            BUTTON_HEIGHT,
        ),
    ]
}

fn placed_swatch(index: usize, offset: f64, strip: Rect) -> Rect {
    let width = ACCENTS.len() as f64 * SWATCH_STEP;
    let x = SWATCH_MARGIN + (index as f64 * SWATCH_STEP - offset).rem_euclid(width);
    let x = if x > strip.size.x && x - width + SWATCH > 0. {
        x - width
    } else {
        x
    };
    rect(strip.pos.x + x, strip.pos.y + SWATCH_MARGIN, SWATCH, SWATCH)
}

pub(super) fn swatch_copies(bounds: Rect, strip: Rect, period: f64) -> impl Iterator<Item = Rect> {
    [0., -period, period]
        .into_iter()
        .map(move |shift| {
            rect(
                bounds.pos.x + shift,
                bounds.pos.y,
                bounds.size.x,
                bounds.size.y,
            )
        })
        .filter(move |r| {
            right(*r) + SWATCH_MARGIN > strip.pos.x && r.pos.x - SWATCH_MARGIN < right(strip)
        })
}

fn mode_rect(left: f64, y: f64, width: f64, index: usize) -> Rect {
    // The source uses three flex segments with a 2 px gap and 2 px less padding on System.
    let segment = (width - 2.) / 3.;
    rect(
        left + index as f64 * (segment + 2.),
        y,
        segment - if index == 2 { 2. } else { 0. },
        36.,
    )
}

fn width(cx: &mut Cx2d, font: &mut DrawText, text: &str) -> f64 {
    tags::measure(cx, font, text)
}

pub(super) fn wrap<'a>(
    cx: &mut Cx2d,
    font: &mut DrawText,
    text: &'a str,
    available: f64,
) -> Vec<&'a str> {
    chrome::notice_lines(text, available, |line| width(cx, font, line))
}

fn put_lines(
    cx: &mut Cx2d,
    font: &mut DrawText,
    pos: Vec2d,
    lines: &[&str],
    height: f64,
    color: u32,
) -> f64 {
    font.color = Vec4f::from_u32(color);
    for (index, line) in lines.iter().enumerate() {
        font.draw_abs(cx, pos + dvec2(0., index as f64 * height), line);
    }
    pos.y + lines.len() as f64 * height
}

impl Gallery {
    fn welcome_plan(&mut self, cx: &mut Cx2d, width: f64, view: f64) -> Plan<'static> {
        let layout = Spacing::new(view);
        let width = width.min(layout.max_width()) - 2. * layout.page;
        let width = width.max(1.);
        let panel_width = if layout.narrow {
            width
        } else {
            (width - layout.gap) / 2.
        };
        let room = (panel_width - 2. * layout.panel).max(1.);
        let title_size = (view * 0.05).clamp(36., 52.);
        self.welcome_heading_text.text_style.font_size = (title_size * 0.75 * 0.96) as f32;
        let full_title = tags::measure(cx, &mut self.welcome_heading_text, "Welcome to GoonCave");
        let split_title = full_title > width || (layout.narrow && width < 360.);
        let title_lines = if split_title { 2. } else { 1. };
        let header = layout.icon
            + 14.
            + title_size * 1.08 * title_lines
            + 8.
            + 24.
            + if layout.narrow { 0. } else { 12. };
        let palette = 2. * layout.panel + layout.heading_height() + 28. + 36. + 16. + SWATCH;
        self.empty_text.text_style.font_size = (layout.body * 0.75) as f32;
        let stats_lines = wrap(cx, &mut self.empty_text, STATISTICS, room);
        let privacy_lines = wrap(cx, &mut self.empty_text, PRIVACY, room);
        let next_lines = wrap(cx, &mut self.empty_text, NEXT, room);
        let error_lines = self.welcome.error.map_or_else(Vec::new, |error| {
            wrap(cx, &mut self.empty_text, error, room)
        });
        // The labels retain their measured CSS widths, so the pair breaks at the original width.
        let (mut choice_widths, next_widths) = if layout.narrow {
            ([113.83, 85.72], [143.11, 135.39])
        } else {
            ([132.89, 102.62], [164.58, 156.11])
        };
        if let Some(selected) = self.welcome.choice {
            choice_widths[usize::from(!selected)] += 24.;
        }
        let card_head = 2. * layout.panel + layout.heading_height() + 20.;
        let buttons_height = |widths| bottom(button_rects(0., 0., room, widths)[1]);
        let statistics = card_head
            + (stats_lines.len() + privacy_lines.len() + error_lines.len()) as f64
                * layout.line_height()
            + if error_lines.is_empty() { 8. } else { 16. }
            + layout.button_top
            + buttons_height(choice_widths);
        let next = card_head
            + next_lines.len() as f64 * layout.line_height()
            + layout.button_top
            + buttons_height(next_widths);
        Plan {
            layout,
            width,
            panel_width,
            header,
            palette,
            statistics,
            next,
            split_title,
            stats_lines,
            privacy_lines,
            error_lines,
            next_lines,
            choice_widths,
            next_widths,
        }
    }

    pub(in crate::app) fn draw_welcome(&mut self, cx: &mut Cx2d, frame: Rect) {
        let palette = self.palette();
        let properties = [
            (
                self.welcome_heading_text.text_style.font_size,
                self.welcome_heading_text.color,
            ),
            (self.empty_text.text_style.font_size, self.empty_text.color),
            (self.bar_text.text_style.font_size, self.bar_text.color),
        ];
        let edge = self.edge_frame(frame);
        let surface = self.surface.color;
        self.surface.color = Vec4f::from_u32(palette.page);
        self.surface.draw_abs(cx, edge);
        self.surface.color = surface;

        let mut viewport = frame.size.x;
        let mut plan = self.welcome_plan(cx, viewport, frame.size.x);
        let overflow = |p: &Plan<'_>| (p.height() + 2. * p.layout.page - frame.size.y).max(0.);
        if cfg!(not(any(target_os = "android", target_os = "ios")))
            && !plan.layout.narrow
            && overflow(&plan) > 0.
        {
            viewport = (viewport - 15.).max(1.);
            plan = self.welcome_plan(cx, viewport, frame.size.x);
        }
        self.welcome.max_scroll = overflow(&plan);
        self.welcome.scroll = self.welcome.scroll.clamp(0., self.welcome.max_scroll);
        self.welcome.targets.clear();
        let start = dvec2(
            frame.pos.x + (viewport - plan.width) * 0.5,
            frame.pos.y + ((frame.size.y - plan.height()) * 0.5).max(plan.layout.page)
                - self.welcome.scroll,
        );
        let layout = plan.layout;
        self.bar_text.text_style.font_size = (layout.button * 0.75) as f32;

        cx.push_clip_rect(edge);
        self.draw_welcome_header(cx, start, &plan, palette, frame.size.x);
        let colours = rect(
            start.x,
            start.y + plan.header + layout.gap,
            plan.width,
            plan.palette,
        );
        self.draw_welcome_colours(cx, colours, layout, palette);

        let lower_top = bottom(colours) + layout.gap;
        let spread = plan.statistics.max(plan.next);
        let statistics = rect(
            start.x,
            lower_top,
            plan.panel_width,
            if layout.narrow {
                plan.statistics
            } else {
                spread
            },
        );
        let next = if layout.narrow {
            rect(
                start.x,
                bottom(statistics) + layout.gap,
                plan.panel_width,
                plan.next,
            )
        } else {
            rect(
                right(statistics) + layout.gap,
                lower_top,
                plan.panel_width,
                spread,
            )
        };
        let help = self.draw_welcome_statistics(cx, statistics, &plan, palette);
        self.draw_welcome_next(cx, next, &plan, palette);
        if self.welcome.help {
            self.draw_welcome_help(cx, frame, help, palette);
        }
        cx.pop_clip_rect();

        [
            (&mut self.welcome_heading_text, properties[0]),
            (&mut self.empty_text, properties[1]),
            (&mut self.bar_text, properties[2]),
        ]
        .into_iter()
        .for_each(|(font, (size, color))| {
            font.text_style.font_size = size;
            font.color = color;
        });
    }

    fn draw_welcome_header(
        &mut self,
        cx: &mut Cx2d,
        at: Vec2d,
        plan: &Plan<'_>,
        palette: Palette,
        view: f64,
    ) {
        let size = plan.layout.icon;
        if self.welcome.icon.is_none() {
            let resource = include_bytes!("../../../../desktop/icons/app-icon-512.png");
            match ::image::load_from_memory_with_format(resource, ::image::ImageFormat::Png)
                .map(|image| image.into_rgba8())
                .map_err(|error| error.to_string())
                .and_then(|pixels| {
                    image_cache::ImageBuffer::new(
                        &pixels,
                        pixels.width() as usize,
                        pixels.height() as usize,
                    )
                    .map_err(|error| format!("{error:?}"))
                }) {
                Ok(data) => self.welcome.icon = Some(data.into_new_texture(cx)),
                Err(error) => eprintln!("[developer] Could not load the bundled app icon: {error}"),
            }
        }
        if let Some(icon) = &self.welcome.icon {
            let previous = self.picture.border_radius;
            self.picture.border_radius = 0.;
            draw_thumbnail(cx, &mut self.picture, icon, rect(at.x, at.y, size, size));
            self.picture.border_radius = previous;
        }
        let title_size = (view * 0.05).clamp(36., 52.);
        self.welcome_heading_text.text_style.font_size = (title_size * 0.75 * 0.96) as f32;
        let title = at + dvec2(0., size + 14.);
        self.welcome_heading_text.color = Vec4f::from_u32(palette.foreground);
        self.welcome_heading_text.draw_abs(cx, title, "Welcome to");
        let (accent, title_bottom) = if plan.split_title {
            (
                title + dvec2(0., title_size * 1.08),
                title.y + title_size * 2.16,
            )
        } else {
            let prefix = width(cx, &mut self.welcome_heading_text, "Welcome to");
            (
                title + dvec2(prefix + title_size * 0.22, 0.),
                title.y + title_size * 1.08,
            )
        };
        self.welcome_heading_text.color = Vec4f::from_u32(palette.accent_link);
        self.welcome_heading_text.draw_abs(cx, accent, "GoonCave");
        self.empty_text.text_style.font_size = 12.;
        self.empty_text.color = Vec4f::from_u32(palette.muted_foreground);
        self.empty_text.draw_abs(
            cx,
            dvec2(at.x, title_bottom + 8.),
            "Make yourself at home, gooner :3",
        );
        self.empty_text.text_style.font_size = (plan.layout.body * 0.75) as f32;
    }

    pub(in crate::app) fn draw_settings_appearance(&mut self, cx: &mut Cx2d, frame: Rect) {
        self.welcome.viewport = frame;
        let colors = self.palette();
        self.welcome.targets.clear();
        let body = crate::app::accounts::list::content(frame);
        let x = body.pos.x + 20.;
        let available = (body.size.x - 40.).max(1.);
        let start = body.pos.y - self.welcome.scroll;
        let mut offset = frame;
        offset.pos.y -= self.welcome.scroll;
        let back = self.draw_accounts_header(cx, offset, "Appearance", "Back to Settings");
        self.welcome_target(cx, back, Action::Back, colors.ring);
        let mut y = start;
        self.info_title.color = Vec4f::from_u32(colors.muted_foreground);
        self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
        if let Some(error) = self.welcome.error {
            for line in wrap(cx, &mut self.info_value, error, available) {
                self.info_value.draw_abs(cx, dvec2(x, y), line);
                y += 20.;
            }
        }
        let mode = rect(body.pos.x, y, body.size.x, 104.);
        self.welcome_panel(cx, mode, colors.section);
        self.info_title.draw_abs(cx, dvec2(x, y + 20.), "MODE");
        self.draw_modes(cx, x, y + 48., available, colors);
        y += mode.size.y + 12.;
        let accent = rect(body.pos.x, y, body.size.x, 128.);
        self.welcome_panel(cx, accent, colors.section);
        self.info_title
            .draw_abs(cx, dvec2(x, y + 20.), "ACCENT COLOUR");
        let strip = rect(
            x - SWATCH_MARGIN,
            y + 48.,
            available + 2. * SWATCH_MARGIN,
            60.,
        );
        self.draw_accents(cx, accent, strip, colors);
        y += accent.size.y + 12.;
        let description = wrap(
            cx,
            &mut self.info_value,
            "Which sections show under every file and post, on this device.",
            available,
        );
        let cell = (available - 4.) / 3.;
        let rows = SECTIONS.map(|(_, _, label)| wrap(cx, &mut self.bar_text, label, cell - 8.));
        let height = 20. + rows.iter().map(Vec::len).max().unwrap_or(1) as f64 * 18.;
        let grid_y = y + 60. + description.len() as f64 * 19.5;
        let group = rect(body.pos.x, y, body.size.x, grid_y - y + height * 2. + 22.);
        self.welcome_panel(cx, group, colors.section);
        self.info_title
            .draw_abs(cx, dvec2(x, y + 20.), "SECTIONS UNDER A FILE");
        for (i, line) in description.iter().enumerate() {
            self.info_value
                .draw_abs(cx, dvec2(x, y + 48. + i as f64 * 19.5), line);
        }
        for (i, (section, _, _)) in SECTIONS.into_iter().enumerate() {
            let r = rect(
                x + (i % 3) as f64 * (cell + 2.),
                grid_y + (i / 3) as f64 * (height + 2.),
                cell,
                height,
            );
            let (fill, ink) = if self.welcome.appearance.shows(section) {
                (colors.primary, colors.primary_foreground)
            } else {
                (colors.button, colors.foreground)
            };
            let accent = Vec4f::from_u32(fill);
            self.outline.draw_vars.set_dyn_instance(
                cx,
                id!(accent),
                &[accent.x, accent.y, accent.z, accent.w],
            );
            let radius = |corner| if i == corner { 8. } else { 4. };
            self.outline.color = vec4f(radius(0), radius(2), radius(5), radius(3));
            self.outline.draw_abs(cx, r);
            self.bar_text.color = Vec4f::from_u32(ink);
            let mut line_y = r.pos.y + (height - rows[i].len() as f64 * 18.) * 0.5;
            for line in &rows[i] {
                let w = width(cx, &mut self.bar_text, line);
                self.bar_text
                    .draw_abs(cx, dvec2(r.pos.x + (cell - w) * 0.5, line_y), line);
                line_y += 18.;
            }
            self.welcome_target(cx, r, Action::Section(section), colors.ring);
        }
        let bottom = self.draw_quick_choices(cx, x, y + group.size.y + 12., available, colors);
        self.welcome.max_scroll = (bottom + 28. - start - body.size.y).max(0.);
        if self.welcome.scroll > self.welcome.max_scroll {
            self.welcome.scroll = self.welcome.max_scroll;
            self.area.redraw(cx);
        }
        self.draw_navigation(cx, frame, Some(4));
        if frame.size.x >= chrome::WIDE {
            self.welcome
                .targets
                .extend((0..4).map(|i| (chrome::menu_row(frame, i), Action::Navigate(i))));
        }
    }

    fn draw_welcome_colours(
        &mut self,
        cx: &mut Cx2d,
        card: Rect,
        spacing: Spacing,
        colors: Palette,
    ) {
        self.welcome_panel(cx, card, colors.section);
        let content = inset(card, spacing.panel);
        let y = top(content) + spacing.heading_height() + 28.;
        chrome::glyph(
            cx,
            &mut self.settings_palette_icon,
            content.pos + dvec2(0., (spacing.heading_height() - 18.) * 0.5),
            18.,
            colors.accent_link,
        );
        self.welcome_heading(cx, content.pos, spacing, colors, "Make it yours");

        self.draw_modes(cx, content.pos.x, y, content.size.x.min(384.), colors);
        let strip = rect(
            content.pos.x - SWATCH_MARGIN,
            y + 46.,
            content.size.x + 2. * SWATCH_MARGIN,
            60.,
        );
        self.draw_accents(cx, card, strip, colors);
    }

    fn draw_modes(&mut self, cx: &mut Cx2d, x: f64, y: f64, available: f64, colors: Palette) {
        for (index, mode) in Mode::ALL.into_iter().enumerate() {
            let r = mode_rect(x, y, available, index);
            let active = self.welcome.appearance.mode == mode;
            let (fill, ink) = if active {
                (colors.primary, colors.primary_foreground)
            } else {
                (colors.button, colors.foreground)
            };
            let shape = match index {
                0 => &mut self.first_segment,
                2 => &mut self.last_segment,
                _ => &mut self.segment,
            };
            shape.color = Vec4f::from_u32(fill);
            shape.draw_abs(cx, r);
            let label = mode.label();
            let text_width = width(cx, &mut self.bar_text, label);
            let pos = r.pos + dvec2(((r.size.x - text_width - 24.) * 0.5).max(0.), 10.);
            let icon = match mode {
                Mode::Light => &mut self.welcome_sun_icon,
                Mode::Dark => &mut self.welcome_moon_icon,
                Mode::System => &mut self.welcome_monitor_icon,
            };
            chrome::glyph(cx, icon, pos, 16., ink);
            self.bar_text.color = Vec4f::from_u32(ink);
            self.bar_text.draw_abs(cx, pos + dvec2(24., -1.), label);
            self.welcome_target(cx, r, Action::Mode(mode), colors.ring);
        }
    }

    fn draw_accents(&mut self, cx: &mut Cx2d, card: Rect, strip: Rect, colors: Palette) {
        self.welcome.strip = strip;
        self.welcome.max_offset = ACCENTS.len() as f64 * SWATCH_STEP;
        let mut hovered = None;
        cx.push_clip_rect(strip);
        for (index, accent) in ACCENTS.into_iter().enumerate() {
            let r = placed_swatch(index, self.welcome.offset, strip);
            let selected = self.welcome.appearance.accent == accent;
            let focused = self.welcome.focus == Some(Action::Accent(accent));
            for copy in swatch_copies(r, strip, self.welcome.max_offset) {
                if self
                    .welcome
                    .hover
                    .is_some_and(|point| strip.contains(point) && copy.contains(point))
                {
                    hovered = Some((accent, copy));
                }
                if selected {
                    self.welcome_round(cx, inset(copy, -5.), 19., accent.swatch());
                    self.welcome_round(cx, inset(copy, -3.), 17., colors.section);
                    self.welcome_round(cx, copy, 14., accent.swatch());
                } else {
                    self.pill(cx, copy, accent.swatch());
                }
                if focused {
                    self.focus_box.color = Vec4f::from_u32(colors.ring);
                    self.focus_box.draw_abs(cx, inset(copy, -7.));
                }
            }
            self.welcome.targets.push((r, Action::Accent(accent)));
        }
        cx.pop_clip_rect();
        if let Some((accent, copy)) = hovered {
            let label = accent.label();
            let size = width(cx, &mut self.bar_text, label) + 16.;
            let left = (copy.pos.x + (copy.size.x - size) * 0.5)
                .clamp(card.pos.x, (right(card) - size).max(card.pos.x));
            let bounds = rect(left, top(copy) - 30., size, 24.);
            self.welcome_round(cx, bounds, 6., colors.popover);
            self.bar_text.color = Vec4f::from_u32(colors.foreground);
            self.bar_text
                .draw_abs(cx, bounds.pos + dvec2(8., 3.), label);
        }
    }

    fn draw_welcome_statistics(
        &mut self,
        cx: &mut Cx2d,
        card: Rect,
        plan: &Plan<'_>,
        colors: Palette,
    ) -> Rect {
        let s = plan.layout;
        let content = inset(card, s.panel);
        self.welcome_panel(cx, card, colors.section);
        chrome::glyph(
            cx,
            &mut self.extra_stats_icon,
            content.pos + dvec2(0., (s.heading_height() - 18.) * 0.5),
            18.,
            colors.accent_link,
        );
        let title = "Help improve GoonCave";
        let title_width = self.welcome_heading(cx, content.pos, s, colors, title);
        let help = rect(
            (content.pos.x + 28. + title_width + 15.6).min(right(content) - 15.),
            top(content) + (s.heading_height() - 14.72) * 0.5,
            14.72,
            14.72,
        );
        self.pill(cx, help, colors.primary);
        self.bar_text.text_style.font_size = 7.68;
        self.bar_text.color = Vec4f::from_u32(colors.primary_foreground);
        let question = width(cx, &mut self.bar_text, "?");
        self.bar_text.draw_abs(
            cx,
            help.pos + dvec2((help.size.x - question) * 0.5, 1.),
            "?",
        );
        self.bar_text.text_style.font_size = (s.button * 0.75) as f32;
        self.welcome_target(cx, help, Action::Help, colors.ring);

        let text_top = top(content) + s.heading_height() + 20.;
        let y = put_lines(
            cx,
            &mut self.empty_text,
            dvec2(content.pos.x, text_top),
            &plan.stats_lines,
            s.line_height(),
            colors.muted_foreground,
        );
        put_lines(
            cx,
            &mut self.empty_text,
            dvec2(content.pos.x, y + 8.),
            &plan.privacy_lines,
            s.line_height(),
            colors.muted_foreground,
        );

        let action_end = bottom(content)
            - if plan.error_lines.is_empty() {
                0.
            } else {
                8. + plan.error_lines.len() as f64 * s.line_height()
            };
        let height = bottom(button_rects(0., 0., plan.body_width(), plan.choice_widths)[1]);
        let choices = button_rects(
            content.pos.x,
            action_end - height,
            plan.body_width(),
            plan.choice_widths,
        );
        for (index, choice) in [true, false].into_iter().enumerate() {
            let active = self.welcome.choice == Some(choice);
            let label = if choice {
                "Allow statistics"
            } else {
                "No thanks"
            };
            self.welcome_button(
                cx,
                choices[index],
                label,
                Action::Choice(choice),
                active,
                active,
                colors,
            );
        }
        if !plan.error_lines.is_empty() {
            put_lines(
                cx,
                &mut self.empty_text,
                dvec2(content.pos.x, action_end + 8.),
                &plan.error_lines,
                s.line_height(),
                colors.accent_link,
            );
        }
        help
    }

    fn draw_welcome_next(&mut self, cx: &mut Cx2d, card: Rect, plan: &Plan<'_>, colors: Palette) {
        let s = plan.layout;
        let content = inset(card, s.panel);
        self.welcome_panel(cx, card, colors.section);
        chrome::glyph(
            cx,
            &mut self.explore_icon,
            content.pos + dvec2(0., (s.heading_height() - 18.) * 0.5),
            18.,
            colors.accent_link,
        );
        self.welcome_heading(cx, content.pos, s, colors, "Next steps");
        put_lines(
            cx,
            &mut self.empty_text,
            content.pos + dvec2(0., s.heading_height() + 20.),
            &plan.next_lines,
            s.line_height(),
            colors.muted_foreground,
        );

        let height = bottom(button_rects(0., 0., plan.body_width(), plan.next_widths)[1]);
        let buttons = button_rects(
            content.pos.x,
            bottom(content) - height,
            plan.body_width(),
            plan.next_widths,
        );
        self.welcome_button(
            cx,
            buttons[0],
            "Connect an account",
            Action::Continue(true),
            true,
            false,
            colors,
        );
        self.welcome_button(
            cx,
            buttons[1],
            "Explore GoonCave",
            Action::Continue(false),
            false,
            false,
            colors,
        );
    }

    fn draw_welcome_help(&mut self, cx: &mut Cx2d, frame: Rect, help: Rect, colors: Palette) {
        let width = 256_f64.min((frame.size.x - 16.).max(1.));
        let x = (help.pos.x + (help.size.x - width) * 0.5).clamp(
            frame.pos.x + 8.,
            (right(frame) - width - 8.).max(frame.pos.x + 8.),
        );
        self.empty_text.text_style.font_size = 10.5;
        let lines = wrap(cx, &mut self.empty_text, HELP, width - 32.);
        let height = lines.len() as f64 * 20. + 32.;
        let y = if bottom(help) + 4. + height > bottom(frame) {
            (top(help) - height - 4.).max(top(frame) + 8.)
        } else {
            bottom(help) + 4.
        };
        let panel = rect(x, y, width, height);
        self.welcome.help_panel = panel;
        self.welcome_round(cx, panel, 16., colors.popover);
        put_lines(
            cx,
            &mut self.empty_text,
            panel.pos + dvec2(16., 16.),
            &lines,
            20.,
            colors.foreground,
        );
    }

    fn welcome_heading(
        &mut self,
        cx: &mut Cx2d,
        at: Vec2d,
        s: Spacing,
        colors: Palette,
        title: &str,
    ) -> f64 {
        self.welcome_heading_text.text_style.font_size = (s.heading * 0.75) as f32;
        self.welcome_heading_text.color = Vec4f::from_u32(colors.foreground);
        self.welcome_heading_text
            .draw_abs(cx, at + dvec2(28., 0.), title);
        width(cx, &mut self.welcome_heading_text, title)
    }

    pub(super) fn welcome_panel(&mut self, cx: &mut Cx2d, area: Rect, color: u32) {
        self.sheet.color = Vec4f::from_u32(color);
        self.sheet.draw_abs(cx, area);
    }

    pub(super) fn welcome_round(&mut self, cx: &mut Cx2d, area: Rect, radius: f32, color: u32) {
        let mut paint = Vec4f::from_u32(color);
        paint.w = radius / 2.;
        self.explore_menu_corner.color = paint;
        self.explore_menu_corner.draw_abs(cx, area);
    }

    fn welcome_button(
        &mut self,
        cx: &mut Cx2d,
        area: Rect,
        label: &str,
        action: Action,
        primary: bool,
        check: bool,
        colors: Palette,
    ) {
        let (background, foreground) = if primary {
            (colors.primary, colors.primary_foreground)
        } else {
            (colors.button, colors.foreground)
        };
        self.pill(cx, area, background);
        let group = width(cx, &mut self.bar_text, label) + if check { 24. } else { 0. };
        let origin = area.pos + dvec2(((area.size.x - group) * 0.5).max(0.), 11.);
        if check {
            chrome::glyph(
                cx,
                &mut self.check_icon,
                origin + dvec2(0., 1.),
                16.,
                foreground,
            );
        }
        self.bar_text.color = Vec4f::from_u32(foreground);
        self.bar_text.draw_abs(
            cx,
            origin + if check { dvec2(24., 0.) } else { dvec2(0., 0.) },
            label,
        );
        self.welcome_target(cx, area, action, colors.ring);
    }

    pub(super) fn welcome_target(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
        action: Action,
        color: u32,
    ) {
        if self.welcome.focus == Some(action) {
            self.focus_pill.color = Vec4f::from_u32(color);
            self.focus_pill.draw_abs(cx, inset(bounds, -2.));
        }
        self.welcome.targets.push((bounds, action));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn welcome_breakpoint_and_button_wrap_match_the_phone_and_desktop_layouts() {
        assert!(Spacing::new(390.).narrow);
        assert!(Spacing::new(832.).narrow);
        assert!(!Spacing::new(833.).narrow);
        assert_eq!(Spacing::new(1024.).max_width(), 896.);
        let desktop = [164.58, 156.11];
        assert_eq!(top(button_rects(0., 0., 347., desktop)[1]), 0.);
        assert_eq!(top(button_rects(0., 0., 315.5, desktop)[1]), 48.);
        assert_eq!(right(mode_rect(38., 0., 314., 2)), 352.);
    }

    #[test]
    fn swatches_wrap_in_both_directions_without_changing_their_identity() {
        let strip = rect(32., 0., 326., 60.);
        let period = ACCENTS.len() as f64 * SWATCH_STEP;
        assert_eq!(placed_swatch(0, 0., strip).pos.x, 38.);
        assert_eq!(placed_swatch(0, period, strip).pos.x, 38.);
        assert_eq!(placed_swatch(0, -period, strip).pos.x, 38.);
        assert_eq!(placed_swatch(1, SWATCH_STEP, strip).pos.x, 38.);
        assert_eq!(placed_swatch(0, 21., strip).pos.x, 17.);

        let wide = rect(0., 0., period, 60.);
        let cut = placed_swatch(0, 21., wide);
        let copies: Vec<_> = swatch_copies(cut, wide, period).map(|r| r.pos.x).collect();
        assert_eq!(copies, [765., -15.]);
        assert_eq!(swatch_copies(cut, strip, period).count(), 1);
    }
}

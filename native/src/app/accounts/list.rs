use super::*;
use crate::accounts::{form, AccessState, Catalog, Engine, Site};
pub(in crate::app) use form::engine_label as account_engine_label;

const TWO_COLUMN_MIN: f64 = 46. * 16.;
const CARD_GAP: f64 = 2.;

#[derive(Clone, Copy)]
enum LogoAsset {
    Png(&'static [u8]),
    Svg(&'static str),
}

pub(in crate::app) enum AccountLogoDraw {
    Bitmap(Texture),
    Vector(Box<DrawSvg>),
}

const ACCOUNT_LOGOS: &[(&[&str], LogoAsset)] = &[
    (
        &["e621.net", "e926.net"],
        LogoAsset::Png(include_bytes!("../../../resources/gallery/AccountE621.png")),
    ),
    (
        &["donmai.us"],
        LogoAsset::Png(include_bytes!(
            "../../../resources/gallery/AccountDanbooru.png"
        )),
    ),
    (
        &["furaffinity.net"],
        LogoAsset::Png(include_bytes!(
            "../../../resources/gallery/AccountFurAffinity.png"
        )),
    ),
    (
        &["inkbunny.net"],
        LogoAsset::Png(include_bytes!(
            "../../../../frontend/public/site-logos/inkbunny.png"
        )),
    ),
    (
        &["derpibooru.org"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/derpibooru.svg"
        )),
    ),
    (
        &["weasyl.com"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/weasyl.svg"
        )),
    ),
    (
        &["bsky.app"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/bluesky.svg"
        )),
    ),
    (
        &["x.com", "twitter.com"],
        LogoAsset::Svg(include_str!("../../../../frontend/public/site-logos/x.svg")),
    ),
    (
        &["pixiv.net"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/pixiv.svg"
        )),
    ),
    (
        &["deviantart.com"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/deviantart.svg"
        )),
    ),
    (
        &["tumblr.com"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/tumblr.svg"
        )),
    ),
    (
        &["newgrounds.com"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/newgrounds.svg"
        )),
    ),
    (
        &["artstation.com"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/artstation.svg"
        )),
    ),
    (
        &["patreon.com"],
        LogoAsset::Svg(include_str!(
            "../../../../frontend/public/site-logos/patreon.svg"
        )),
    ),
];

pub(in crate::app) struct ListLayout {
    pub rows: Vec<(Rect, usize)>,
    pub add: Option<Rect>,
    pub(super) favorites: Vec<(Rect, favorites::Action, &'static str)>,
    pub end: f64,
}

fn rect(pos: Vec2d, w: f64, h: f64) -> Rect {
    Rect {
        pos,
        size: dvec2(w.max(1.), h.max(1.)),
    }
}

pub(in crate::app) fn content(frame: Rect) -> Rect {
    let (left, top, right) = if frame.size.x >= chrome::WIDE {
        (280., 98., 28.)
    } else if frame.size.x >= 768. {
        (28., 98., 28.)
    } else {
        (16., 90., 16.)
    };
    rect(
        frame.pos + dvec2(left, top),
        frame.size.x - left - right,
        frame.size.y - top,
    )
}

pub(in crate::app) fn account_engine_features(engine: &Engine) -> Vec<&'static str> {
    [
        ("Favorites", engine.default_capabilities.favorites),
        ("Tag search", engine.supports_explore_tag_search),
        (
            "Hot",
            engine
                .supported_explore_sorts
                .iter()
                .any(|sort| sort == "hot"),
        ),
        (
            "Popular",
            engine
                .supported_explore_sorts
                .iter()
                .any(|sort| sort == "popular"),
        ),
        ("Vote", engine.default_capabilities.vote),
        ("Relations", engine.supports_relations),
        ("Pools", engine.supports_pools),
    ]
    .into_iter()
    .filter_map(|(name, available)| available.then_some(name))
    .collect()
}

fn authority(url: &str) -> &str {
    url.split_once("://")
        .map_or(url, |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
}

fn offered(catalog: &Catalog, sites: &[Site]) -> Vec<usize> {
    form::presets(catalog, sites)
        .into_iter()
        .filter_map(|preset| {
            catalog
                .presets
                .iter()
                .position(|entry| entry.key == preset.key)
        })
        .collect()
}

#[derive(Clone, Copy)]
pub(in crate::app) enum Face {
    First,
    Last,
    Middle,
    Single,
    Grid,
}

impl Face {
    pub(in crate::app) fn stacked(index: usize, count: usize) -> Self {
        if count == 1 {
            Self::Single
        } else if index == 0 {
            Self::First
        } else if index + 1 == count {
            Self::Last
        } else {
            Self::Middle
        }
    }

    fn half_radii(self) -> Vec2f {
        // Makepad doubles the radius parameters of box_y.
        match self {
            Self::First => vec2(12., 4.),
            Self::Last => vec2(4., 12.),
            Self::Middle => vec2(4., 4.),
            Self::Single => vec2(12., 12.),
            Self::Grid => vec2(10., 10.),
        }
    }
}

fn columns(width: f64) -> usize {
    if width >= TWO_COLUMN_MIN {
        2
    } else {
        1
    }
}

fn layout_rows(bounds: Rect, heights: &[f64]) -> (Vec<(Rect, Face)>, f64) {
    let count = columns(bounds.size.x);
    let width = (bounds.size.x - CARD_GAP * (count - 1) as f64) / count as f64;
    let mut y = bounds.pos.y;
    let mut rects = Vec::with_capacity(heights.len());
    for chunk in heights.chunks(count) {
        let height = chunk.iter().copied().fold(0., f64::max);
        for col in 0..chunk.len() {
            let at = rects.len();
            let face = if count > 1 {
                Face::Grid
            } else {
                Face::stacked(at, heights.len())
            };
            rects.push((
                rect(
                    dvec2(bounds.pos.x + (width + CARD_GAP) * col as f64, y),
                    width,
                    height,
                ),
                face,
            ));
        }
        y += height + CARD_GAP;
    }
    (rects, if heights.is_empty() { y } else { y - CARD_GAP })
}

fn title_width(card_width: f64) -> f64 {
    // Two 16px insets, a 28px logo, a 16px chevron and two 12px gaps.
    (card_width - 100.).max(1.)
}

fn measure(cx: &mut Cx2d, text: &mut DrawText, value: &str) -> f64 {
    tags::measure(cx, text, value)
}

fn ellipsize(cx: &mut Cx2d, text: &mut DrawText, value: &str, width: f64) -> String {
    if measure(cx, text, value) <= width {
        return value.to_owned();
    }
    let hint = measure(cx, text, "…");
    let end = value
        .char_indices()
        .map(|(i, _)| i)
        .take_while(|i| measure(cx, text, &value[..*i]) + hint <= width)
        .last()
        .unwrap_or(0);
    format!("{}…", &value[..end])
}

#[derive(Clone)]
struct Badge {
    name: &'static str,
    access: String,
}

struct Configured {
    name: String,
    url: String,
    off: bool,
    badges: Vec<Badge>,
    problem: Option<String>,
}

impl From<&Site> for Configured {
    fn from(site: &Site) -> Self {
        let facets = [
            ("Read", Some(&site.access.read)),
            ("Favorites", site.access.favorites.as_ref()),
            ("Login", site.access.login.as_ref()),
        ];
        let problem = facets
            .iter()
            .filter_map(|(_, state)| *state)
            .find_map(first_problem);
        let badges = facets
            .into_iter()
            .filter_map(|(name, state)| {
                Some(Badge {
                    name,
                    access: state?.state.clone(),
                })
            })
            .collect();
        Self {
            name: site.name.clone(),
            url: site.base_url.clone(),
            off: !site.enabled,
            badges,
            problem,
        }
    }
}

fn first_problem(state: &AccessState) -> Option<String> {
    matches!(state.state.as_str(), "missing" | "refused")
        .then(|| state.message.as_ref().filter(|s| !s.is_empty()).cloned())
        .flatten()
}

struct BadgeLayout<'a> {
    badges: Vec<(&'a Badge, Rect)>,
    height: f64,
}

fn badge_layout<'a>(
    cx: &mut Cx2d,
    font: &mut DrawText,
    badges: &'a [Badge],
    width: f64,
) -> BadgeLayout<'a> {
    let mut layout = Vec::with_capacity(badges.len());
    let mut x = 0.;
    let mut y = 0.;
    for badge in badges {
        let w = (measure(cx, font, badge.name) + 36.).min(width);
        if x > 0. && x + w > width {
            x = 0.;
            y += 28.;
        }
        layout.push((badge, rect(dvec2(x, y), w, 24.)));
        x += w + 4.;
    }
    BadgeLayout {
        badges: layout,
        height: y + 24.,
    }
}

impl Gallery {
    pub(in crate::app) fn draw_accounts_header(
        &mut self,
        cx: &mut Cx2d,
        frame: Rect,
        title: &str,
        back: &str,
    ) -> Rect {
        let colors = self.palette();
        let body = content(frame);
        let top = frame.pos.y + if frame.size.x >= 768. { 16. } else { 8. };
        let left = body.pos.x;
        self.info_value.color = Vec4f::from_u32(colors.primary);
        let width = (36. + measure(cx, &mut self.info_value, back)).min(body.size.x);
        let back_hit = rect(dvec2(left, top - 5.), width, 32.);
        chrome::glyph(
            cx,
            &mut self.back_icon,
            dvec2(left + 1., top + 6.),
            13.,
            colors.primary,
        );
        self.info_value
            .draw_abs(cx, dvec2(left + 25., top + 3.), back);
        self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
        let chip_space = if self.offline {
            self.offline_badge_width(cx) + 8.
        } else {
            0.
        };
        let title = ellipsize(
            cx,
            &mut self.info_title,
            &title.to_uppercase(),
            body.size.x - chip_space,
        );
        let title_width = measure(cx, &mut self.info_title, &title);
        let previous = self.info_title.color;
        self.info_title.color = Vec4f::from_u32(colors.foreground);
        self.info_title
            .draw_abs(cx, dvec2(left, body.pos.y - 39.), &title);
        self.info_title.color = previous;
        self.draw_offline_badge(cx, dvec2(left + title_width + 8., body.pos.y - 42.));
        back_hit
    }

    pub(in crate::app) fn account_logo_index(url: &str) -> Option<usize> {
        let host = authority(url).split(':').next().unwrap_or_default();
        let matches = |domain: &str| {
            let at = host.len().saturating_sub(domain.len());
            host.get(at..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(domain))
                && (at == 0 || host.as_bytes()[at - 1] == b'.')
        };
        ACCOUNT_LOGOS
            .iter()
            .position(|(domains, _)| domains.iter().any(|domain| matches(domain)))
    }

    pub(in crate::app) fn draw_account_logo(&mut self, cx: &mut Cx2d, url: &str, bounds: Rect) {
        let colors = self.palette();
        self.draw_account_logo_with_ink(
            cx,
            Self::account_logo_index(url),
            bounds,
            colors.foreground,
        );
    }

    pub(in crate::app) fn draw_account_logo_with_ink(
        &mut self,
        cx: &mut Cx2d,
        logo: Option<usize>,
        bounds: Rect,
        ink: u32,
    ) {
        let opacity = (ink & 0xff) as f32 / 255.;
        let drawable = logo.and_then(|index| {
            self.account_logos
                .entry(index)
                .or_insert_with(|| match ACCOUNT_LOGOS[index].1 {
                    LogoAsset::Svg(source) => {
                        let mut draw = cx.with_vm(DrawSvg::script_new_with_default);
                        draw.load_from_str(source);
                        if let Some(doc) = draw.svg_doc.as_ref() {
                            let (w, h) = doc.logical_size();
                            draw.content_bounds = (0., 0., w, h);
                            draw.content_size = dvec2(w as f64, h as f64);
                        }
                        Some(AccountLogoDraw::Vector(Box::new(draw)))
                    }
                    LogoAsset::Png(bytes) => {
                        let decoded =
                            ::image::load_from_memory_with_format(bytes, ::image::ImageFormat::Png)
                                .map(|bitmap| bitmap.into_rgba8())
                                .map_err(|error| error.to_string())
                                .and_then(|bitmap| {
                                    image_cache::ImageBuffer::new(
                                        &bitmap,
                                        bitmap.width() as usize,
                                        bitmap.height() as usize,
                                    )
                                    .map_err(|error| format!("{error:?}"))
                                });
                        match decoded {
                            Ok(data) => Some(AccountLogoDraw::Bitmap(data.into_new_texture(cx))),
                            Err(error) => {
                                eprintln!(
                                    "[developer] Could not decode bundled site logo: {error}"
                                );
                                None
                            }
                        }
                    }
                })
                .as_mut()
        });
        match drawable {
            Some(AccountLogoDraw::Vector(draw)) => {
                draw.opacity = opacity;
                draw.draw_abs(cx, bounds);
            }
            Some(AccountLogoDraw::Bitmap(texture)) => {
                let radius = self.picture.border_radius;
                let old_opacity = self.picture.opacity;
                self.picture.border_radius = 0.;
                self.picture.opacity = opacity;
                self.picture.draw_vars.set_texture(0, texture);
                let mut fitted = bounds;
                if let Some((w, h)) = texture.get_format(cx).vec_width_height() {
                    let scale = (bounds.size.x / w as f64).min(bounds.size.y / h as f64);
                    fitted.size = dvec2(w as f64, h as f64) * scale;
                    fitted.pos += (bounds.size - fitted.size) * 0.5;
                }
                self.picture.draw_abs(cx, fitted);
                self.picture.opacity = old_opacity;
                self.picture.border_radius = radius;
            }
            None => {
                chrome::glyph(
                    cx,
                    &mut self.account_globe_icon,
                    bounds.pos,
                    bounds.size.x.min(bounds.size.y),
                    ink,
                );
            }
        }
    }

    pub(in crate::app) fn draw_account_segment(&mut self, cx: &mut Cx2d, row: Rect, face: Face) {
        self.draw_segment_with_state(cx, row, face, false, false);
    }

    pub(in crate::app) fn draw_segment_with_state(
        &mut self,
        cx: &mut Cx2d,
        row: Rect,
        face: Face,
        hovered: bool,
        focused: bool,
    ) {
        let radii = face.half_radii();
        let colors = self.palette();
        let outline = Vec4f::from_u32(colors.ring);
        self.account_card_surface.color = Vec4f::from_u32(if hovered {
            colors.muted
        } else {
            colors.section
        });
        let vars = &mut self.account_card_surface.draw_vars;
        vars.set_dyn_instance(cx, id!(radii), &[radii.x, radii.y]);
        vars.set_dyn_instance(
            cx,
            id!(outline),
            &[outline.x, outline.y, outline.z, f32::from(focused)],
        );
        self.account_card_surface.draw_abs(cx, row);
    }

    fn account_card(&mut self, cx: &mut Cx2d, row: Rect, face: Face, url: &str) {
        let colors = self.palette();
        self.draw_account_segment(cx, row, face);
        let middle = row.pos.y + row.size.y * 0.5;
        self.draw_account_logo(
            cx,
            url,
            rect(dvec2(row.pos.x + 16., middle - 14.), 28., 28.),
        );
        chrome::glyph(
            cx,
            &mut self.account_next_icon,
            dvec2(row.pos.x + row.size.x - 32., middle - 8.),
            16.,
            colors.muted_foreground,
        );
    }

    pub(in crate::app) fn draw_account_suggestions(
        &mut self,
        cx: &mut Cx2d,
        bounds: Rect,
    ) -> (Vec<(Rect, usize)>, f64) {
        let colors = self.palette();
        let Some(catalog) = &self.accounts.catalog else {
            return (Vec::new(), bounds.pos.y);
        };
        let suggestions: Vec<_> = offered(catalog, &self.accounts.sites)
            .into_iter()
            .map(|i| {
                let preset = &catalog.presets[i];
                let name = form::preset_name(preset).to_owned();
                let features = catalog
                    .engines
                    .iter()
                    .find(|e| e.engine == preset.engine)
                    .map_or_else(String::new, |engine| {
                        account_engine_features(engine).join(" · ")
                    });
                (i, name, preset.base_url.clone(), features)
            })
            .collect();
        let card_width = (bounds.size.x - CARD_GAP * (columns(bounds.size.x) - 1) as f64)
            / columns(bounds.size.x) as f64;
        let width = title_width(card_width);
        let lines: Vec<_> = suggestions
            .iter()
            .map(|(_, _, _, features)| {
                chrome::notice_lines(features, width, |line| {
                    measure(cx, &mut self.empty_label, line)
                })
            })
            .collect();
        let heights: Vec<_> = lines
            .iter()
            .map(|pieces| {
                66. + if pieces.is_empty() {
                    0.
                } else {
                    4. + 16. * pieces.len() as f64
                }
            })
            .collect();
        let (geometry, end) = layout_rows(bounds, &heights);
        let mut targets = Vec::with_capacity(geometry.len());
        for (((index, name, url, _), lines), (r, face)) in
            suggestions.iter().zip(lines).zip(geometry)
        {
            self.account_card(cx, r, face, url);
            let pos = r.pos + dvec2(56., 12.);
            let name = ellipsize(cx, &mut self.info_label, name, width);
            self.info_label.draw_abs(cx, pos, &name);
            let host = ellipsize(cx, &mut self.info_value, authority(url), width);
            self.info_value.draw_abs(cx, pos + dvec2(0., 20.), &host);
            self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
            for (i, line) in lines.into_iter().enumerate() {
                self.empty_label
                    .draw_abs(cx, pos + dvec2(0., 44. + i as f64 * 16.), line);
            }
            self.empty_label.color = Vec4f::from_u32(colors.foreground);
            targets.push((r, *index));
        }
        (targets, end)
    }

    pub(in crate::app) fn draw_accounts_list(&mut self, cx: &mut Cx2d, bounds: Rect) -> ListLayout {
        let colors = self.palette();
        let mut layout = ListLayout {
            rows: Vec::new(),
            add: None,
            favorites: Vec::new(),
            end: bounds.pos.y,
        };
        let left = bounds.pos.x;
        let mut y = bounds.pos.y;
        let paragraph = |cx: &mut Cx2d, font: &mut DrawText, y: &mut f64, message: &str| {
            for line in chrome::notice_lines(message, bounds.size.x, |s| measure(cx, font, s)) {
                font.draw_abs(cx, dvec2(left, *y + 3.), line);
                *y += 20.;
            }
            *y += 12.;
        };
        if let Some(error) = self.accounts.error.as_ref() {
            self.info_value.color = Vec4f::from_u32(colors.destructive);
            paragraph(cx, &mut self.info_value, &mut y, error);
            self.info_value.color = Vec4f::from_u32(colors.muted_foreground);
        }
        if self.accounts.busy && self.accounts.sites.is_empty() {
            paragraph(cx, &mut self.info_value, &mut y, "Loading booru sites…");
            layout.end = y;
            return layout;
        }
        if self.accounts.sites.is_empty() {
            paragraph(
                cx,
                &mut self.info_value,
                &mut y,
                "Add a site to browse it in Explore and sync your favorites.",
            );
        } else {
            paragraph(
                cx,
                &mut self.info_value,
                &mut y,
                "Your sites and what works on each. Open a site to fix what does not.",
            );
            y = self.draw_favorites(cx, bounds, y, &mut layout.favorites);
            let sites: Vec<_> = self.accounts.sites.iter().map(Configured::from).collect();
            let card_width = (bounds.size.x - CARD_GAP * (columns(bounds.size.x) - 1) as f64)
                / columns(bounds.size.x) as f64;
            let width = title_width(card_width);
            let problems: Vec<_> = sites
                .iter()
                .map(|site| {
                    site.problem.as_deref().map_or_else(Vec::new, |problem| {
                        chrome::notice_lines(problem, width, |line| {
                            measure(cx, &mut self.empty_label, line)
                        })
                    })
                })
                .collect();
            let badges: Vec<_> = sites
                .iter()
                .map(|site| badge_layout(cx, &mut self.empty_label, &site.badges, width))
                .collect();
            let heights: Vec<_> = badges
                .iter()
                .zip(&problems)
                .map(|(b, p)| {
                    50. + b.height
                        + if p.is_empty() {
                            0.
                        } else {
                            4. + p.len() as f64 * 16.
                        }
                })
                .collect();
            let (geometry, end) =
                layout_rows(rect(dvec2(left, y), bounds.size.x, bounds.size.y), &heights);
            for (index, (((site, badge), problem), (r, face))) in sites
                .iter()
                .zip(badges)
                .zip(problems)
                .zip(geometry)
                .enumerate()
            {
                self.account_card(cx, r, face, &site.url);
                let pos = r.pos + dvec2(56., 12.);
                let suffix = if site.off { " · off" } else { "" };
                let suffix_width = measure(cx, &mut self.info_value, suffix);
                let name = ellipsize(
                    cx,
                    &mut self.info_label,
                    &site.name,
                    (width - suffix_width).max(1.),
                );
                self.info_label.draw_abs(cx, pos, &name);
                if site.off {
                    let w = measure(cx, &mut self.info_label, &name);
                    self.info_value.draw_abs(cx, pos + dvec2(w, 0.), suffix);
                }
                for (badge, relative) in badge.badges {
                    self.draw_account_badge(
                        cx,
                        badge,
                        Rect {
                            pos: pos + dvec2(0., 24.) + relative.pos,
                            size: relative.size,
                        },
                    );
                }
                let y = pos.y + 28. + badge.height;
                self.empty_label.color = Vec4f::from_u32(colors.muted_foreground);
                for (i, line) in problem.into_iter().enumerate() {
                    self.empty_label
                        .draw_abs(cx, dvec2(pos.x, y + i as f64 * 16.), line);
                }
                self.empty_label.color = Vec4f::from_u32(colors.foreground);
                layout.rows.push((r, index));
            }
            y = end + 12.;
        }
        let add = rect(dvec2(left, y), 112., 36.);
        self.capsule.color = Vec4f::from_u32(colors.button);
        self.capsule.draw_abs(cx, add);
        chrome::glyph(
            cx,
            &mut self.account_plus_icon,
            add.pos + dvec2(16., 10.),
            16.,
            colors.foreground,
        );
        self.info_label
            .draw_abs(cx, add.pos + dvec2(40., 7.), "Add site");
        layout.add = Some(add);
        layout.end = y + 36.;
        layout
    }

    fn draw_account_badge(&mut self, cx: &mut Cx2d, badge: &Badge, r: Rect) {
        let colors = self.palette();
        let (tone, icon) = match badge.access.as_str() {
            "ok" => (colors.success, &mut self.check_icon),
            "missing" => (colors.warning, &mut self.account_warning_icon),
            "refused" => (colors.destructive, &mut self.close_icon),
            _ => (colors.muted_foreground, &mut self.account_minus_icon),
        };
        let (border, background) = if matches!(badge.access.as_str(), "ok" | "missing" | "refused")
        {
            (tone & 0xffffff00 | 115, tone & 0xffffff00 | 31)
        } else {
            (colors.outline, colors.section)
        };
        self.capsule.color = Vec4f::from_u32(border);
        self.capsule.draw_abs(cx, r);
        let inner = Rect {
            pos: r.pos + dvec2(1., 1.),
            size: r.size - dvec2(2., 2.),
        };
        self.capsule.color = Vec4f::from_u32(colors.section);
        self.capsule.draw_abs(cx, inner);
        self.capsule.color = Vec4f::from_u32(background);
        self.capsule.draw_abs(cx, inner);
        chrome::glyph(cx, icon, r.pos + dvec2(8., 5.), 14., tone);
        self.empty_label.color = Vec4f::from_u32(colors.foreground);
        let label = ellipsize(
            cx,
            &mut self.empty_label,
            badge.name,
            (r.size.x - 32.).max(1.),
        );
        self.empty_label
            .draw_abs(cx, r.pos + dvec2(26., 5.), &label);
    }
}

#[test]
fn segmented_cards_use_available_content_width_and_align_row_heights() {
    let phone = rect(dvec2(16., 90.), 358., 754.);
    let (cards, end) = layout_rows(phone, &[102., 102., 86.]);
    assert!(matches!(cards[0].1, Face::First));
    assert!(matches!(cards[1].1, Face::Middle));
    assert!(matches!(cards[2].1, Face::Last));
    assert_eq!(cards[1].0.pos, dvec2(16., 194.));
    assert_eq!(end, 384.);

    let wide = rect(dvec2(280., 98.), 740., 670.);
    let (cards, end) = layout_rows(wide, &[86., 102., 86.]);
    assert!(cards.iter().all(|(_, face)| matches!(face, Face::Grid)));
    assert_eq!(cards[1].0.pos, dvec2(651., 98.));
    assert_eq!(cards[0].0.size, dvec2(369., 102.));
    assert_eq!(cards[2].0.pos, dvec2(280., 202.));
    assert_eq!(end, 288.);
}

#[tokio::test]
async fn suggestions_exclude_configured_hosts_and_keep_the_original_order() {
    let catalog = crate::accounts::catalog().unwrap();
    let root = tempfile::tempdir().unwrap();
    let db =
        gooncave_core::db::Database::open(&root.path().join("data"), &root.path().join("library"))
            .unwrap();
    let site = crate::accounts::create(
        &db,
        serde_json::json!({
            "name":"My renamed account",
            "engine":"e621",
            "baseUrl":"https://e621.net",
            "enabled":false
        }),
    )
    .await
    .unwrap();
    let suggestions = offered(&catalog, &[site]);
    let keys: Vec<_> = suggestions
        .iter()
        .map(|&i| catalog.presets[i].key.as_str())
        .collect();
    assert_eq!(keys, ["E926", "DANBOORU", "RULE34", "FURAFFINITY"]);
    let suggested = &catalog.presets[suggestions[0]];
    let engine = catalog
        .engines
        .iter()
        .find(|e| e.engine == suggested.engine)
        .unwrap();
    assert_eq!(
        account_engine_features(engine),
        [
            "Favorites",
            "Tag search",
            "Hot",
            "Popular",
            "Vote",
            "Relations",
            "Pools"
        ]
    );
    assert_eq!(
        Gallery::account_logo_index("https://e621.net.evil.invalid"),
        None
    );
    assert_eq!(
        Gallery::account_logo_index("https://danbooru.donmai.us"),
        Some(1)
    );
    assert_eq!(
        Gallery::account_logo_index("https://www.furaffinity.net"),
        Some(2)
    );
}

#[test]
fn bundled_logo_domains_match_subdomains_and_only_their_own_hosts() {
    for (index, (domains, _)) in ACCOUNT_LOGOS.iter().enumerate() {
        for domain in *domains {
            assert_eq!(
                Gallery::account_logo_index(&format!("https://www.{domain}:8443/path")),
                Some(index)
            );
            assert_eq!(
                Gallery::account_logo_index(&format!("https://{domain}.fixture.invalid")),
                None
            );
        }
    }
    assert_eq!(
        Gallery::account_logo_index("https://WWW.PIXIV.NET"),
        Gallery::account_logo_index("https://pixiv.net")
    );
    assert_eq!(Gallery::account_logo_index("http://127.0.0.1:8123"), None);
}

#[test]
fn segmented_cards_round_the_top_and_bottom_of_each_column() {
    assert_eq!(Face::stacked(0, 3).half_radii(), vec2(12., 4.));
    assert_eq!(Face::stacked(1, 3).half_radii(), vec2(4., 4.));
    assert_eq!(Face::stacked(2, 3).half_radii(), vec2(4., 12.));
    assert_eq!(Face::stacked(0, 1).half_radii(), vec2(12., 12.));
    assert_eq!(Face::Grid.half_radii(), vec2(10., 10.));
}

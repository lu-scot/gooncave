use super::*;
use gooncave_core::ExploreComment;
use makepad_widgets::makepad_platform::OpenUrlInPlace;

const LINE: f64 = 20.;
const FOLD: f64 = 96. * 16.;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Target {
    Retry,
    Fold,
    Reveal((usize, usize)),
    Open { url: String, id: (usize, usize) },
}

#[derive(Default)]
pub(in crate::app) struct Comments {
    pub(super) result: Option<Result<Vec<ExploreComment>, String>>,
    actions: TextActions,
}

#[derive(Default)]
pub(super) struct TextActions {
    pub(super) expanded: bool,
    pub(super) revealed: HashSet<(usize, usize)>,
    pub(super) targets: Vec<(Rect, Target)>,
}

impl TextActions {
    pub(super) fn hit_at(&self, point: Vec2d) -> bool {
        self.targets
            .iter()
            .any(|(bounds, _)| bounds.contains(point))
    }

    pub(super) fn tap(&mut self, cx: &mut Cx, point: Vec2d) -> bool {
        let Some((_, target)) = self.targets.iter().rev().find(|(r, _)| r.contains(point)) else {
            return false;
        };
        match target {
            Target::Retry => return true,
            Target::Fold => self.expanded = !self.expanded,
            Target::Reveal(key) => {
                self.revealed.insert(*key);
            }
            Target::Open { url, .. } => cx.open_url(url, OpenUrlInPlace::No),
        }
        false
    }

    pub(super) fn limit(&self, y: f64, fold: f64) -> f64 {
        if self.expanded {
            f64::INFINITY
        } else {
            y + fold + FOLD_SLACK
        }
    }

    pub(super) fn draw_folded(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        flow: Flow,
        top: f64,
        fold: f64,
    ) -> f64 {
        let (cut, toggle) = fold_bounds(flow.left, top, flow.y, fold, self.expanded);
        flow.draw(
            g,
            cx,
            cut,
            toggle.is_some() && !self.expanded,
            &mut self.targets,
        );
        if let Some(bounds) = toggle {
            self.targets.push((bounds, Target::Fold));
        }
        draw_fold_toggle(g, cx, toggle, cut, self.expanded)
    }
}

impl Comments {
    pub(in crate::app) fn hit_at(&self, point: Vec2d) -> bool {
        self.actions.hit_at(point)
    }

    pub(in crate::app) fn tap(&mut self, cx: &mut Cx, point: Vec2d) -> bool {
        self.actions.tap(cx, point)
    }

    pub(super) fn draw(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        y: f64,
        width: f64,
    ) -> f64 {
        self.actions.targets.clear();
        let result = self.result.take();
        let end = match &result {
            Some(Ok(comments)) if !comments.is_empty() => {
                self.draw_list(g, cx, left, y, width, comments)
            }
            Some(Err(message)) => {
                self.draw_error(g, cx, dvec2(left, y), width, message, (g.offline, false))
            }
            _ => y,
        };
        self.result = result;
        end
    }

    pub(in crate::app) fn draw_error(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        origin: Vec2d,
        width: f64,
        message: &str,
        (offline, retrying): (bool, bool),
    ) -> f64 {
        self.actions.targets.clear();
        let (left, y) = (origin.x, origin.y);
        let y = heading(g, cx, left, y, width, "COMMENTS");
        let label = if offline {
            "Comments come from the site, so they load when you reconnect.".to_owned()
        } else {
            format!("Comments failed to load: {message}")
        };
        let retry = (!offline && !retrying).then_some(56.);
        let text_width = (width - retry.map_or(0., |r| r + 12.)).max(1.);
        let lines = chrome::notice_lines(&label, text_width, |text| {
            tags::measure(cx, &mut g.info_value, text)
        });
        let height = (lines.len() as f64 * LINE).max(if retry.is_some() { 32. } else { LINE });
        g.info_value.color = Vec4f::from_u32(if offline {
            g.palette().muted_foreground
        } else {
            g.palette().destructive
        });
        for (i, line) in lines.into_iter().enumerate() {
            g.info_value
                .draw_abs(cx, dvec2(left, y + LINE * i as f64), line);
        }
        g.info_value.color = Vec4f::from_u32(g.palette().muted_foreground);
        if let Some(retry) = retry {
            let bounds = within(
                dvec2(left + width - retry, y + (height - 32.) / 2.),
                retry,
                32.,
            );
            g.capsule.color = Vec4f::from_u32(g.palette().muted);
            g.capsule.draw_abs(cx, bounds);
            let text_width = tags::measure(cx, &mut g.empty_label, "Retry");
            g.empty_label.color = Vec4f::from_u32(g.palette().foreground);
            g.empty_label.draw_abs(
                cx,
                bounds.pos + dvec2((retry - text_width) / 2., 8.),
                "Retry",
            );
            self.actions.targets.push((bounds, Target::Retry));
        }
        y + height + 16.
    }

    fn draw_list(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        y: f64,
        width: f64,
        comments: &[ExploreComment],
    ) -> f64 {
        self.actions.targets.clear();
        if comments.is_empty() {
            return y;
        }
        let y = heading(
            g,
            cx,
            left,
            y,
            width,
            &format!("COMMENTS ({})", comments.len()),
        );
        self.draw_body(g, cx, left, y, width, comments)
    }

    pub(in crate::app) fn draw_body(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        y: f64,
        width: f64,
        comments: &[ExploreComment],
    ) -> f64 {
        self.actions.targets.clear();
        let measure = text_measure(g, cx, width);
        let limit = self.actions.limit(y, FOLD);
        let mut flow = Flow::new(left, y, width, limit);
        for (index, comment) in comments.iter().enumerate() {
            if index != 0 {
                flow.y += 12.;
            }
            flow.text(
                g,
                cx,
                &comment.author,
                Style {
                    strong: true,
                    ink: g.palette().foreground,
                    ..Style::body(g)
                },
                None,
            );
            flow.x += 12.;
            let date = comment
                .created_at
                .as_deref()
                .map(info::local_date_time)
                .unwrap_or_else(|| "—".into());
            flow.text(g, cx, &date, Style::body(g), None);
            if let Some(score) = comment.score {
                flow.x += 12.;
                flow.text(g, cx, &format!("Score {score}"), Style::body(g), None);
            }
            flow.new_line();
            flow.y += 2.;
            flow.right = left + measure;
            flow.markdown(g, cx, &comment.body, index, &self.actions.revealed);
            flow.right = left + width;
            flow.x = flow.left;
            if flow.y > limit {
                break;
            }
        }
        self.actions.draw_folded(g, cx, flow, y, FOLD)
    }
}

pub(super) fn text_measure(g: &mut Gallery, cx: &mut Cx2d, width: f64) -> f64 {
    width.min(70. * tags::measure(cx, &mut g.info_value, "0"))
}

pub(super) fn heading(g: &mut Gallery, cx: &mut Cx2d, x: f64, y: f64, w: f64, title: &str) -> f64 {
    g.surface.color = Vec4f::from_u32(g.palette().outline);
    g.surface.draw_abs(cx, within(dvec2(x, y), w, 1.));
    g.info_title.draw_abs(cx, dvec2(x, y + 18.), title);
    y + 49.
}

#[derive(Clone, Copy)]
struct Style {
    ink: u32,
    strong: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    spoiler: bool,
}

impl Style {
    fn body(g: &Gallery) -> Self {
        Self {
            ink: g.palette().muted_foreground,
            strong: false,
            italic: false,
            underline: false,
            strike: false,
            spoiler: false,
        }
    }
}

impl Style {
    fn font(self, g: &mut Gallery) -> &mut DrawText {
        if self.strong {
            &mut g.info_label
        } else if self.italic {
            &mut g.explore_comment_italic
        } else {
            &mut g.info_value
        }
    }
}

struct Piece {
    bounds: Rect,
    text: String,
    style: Style,
    target: Option<Target>,
}

pub(super) struct Flow {
    left: f64,
    right: f64,
    x: f64,
    y: f64,
    limit: f64,
    items: Vec<Piece>,
    quote_bars: Vec<Rect>,
}

impl Flow {
    pub(super) fn end_y(&self) -> f64 {
        self.y
    }

    pub(super) fn foreground(&mut self, ink: u32) {
        for item in &mut self.items {
            if !matches!(item.target, Some(Target::Open { .. })) {
                item.style.ink = ink;
            }
        }
    }

    pub(super) fn translate(&mut self, offset: Vec2d) {
        for item in &mut self.items {
            item.bounds.pos += offset;
        }
        for bar in &mut self.quote_bars {
            bar.pos += offset;
        }
    }
    pub(super) fn new(left: f64, y: f64, width: f64, limit: f64) -> Self {
        Self {
            left,
            right: left + width,
            x: left,
            y,
            limit,
            items: Vec::new(),
            quote_bars: Vec::new(),
        }
    }

    pub(super) fn markdown(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        text: &str,
        index: usize,
        shown: &HashSet<(usize, usize)>,
    ) {
        let left = self.left;
        let measure = self.right - left;
        let mut lines = text.split_inclusive('\n').peekable();
        let mut offset = 0;
        while let Some(line) = lines.next() {
            let (depth, text) = quote(line);
            let mut run = String::from(text);
            let start = offset;
            offset += line.len();
            while lines.peek().is_some_and(|next| quote(next).0 == depth) {
                let next = lines.next().unwrap();
                run.push_str(quote(next).1);
                offset += next.len();
            }
            if depth != 0 {
                self.y += 4.;
            }
            let top = self.y;
            self.left = left + (depth as f64 * 13.).min(measure * 0.5);
            self.x = self.left;
            inline(
                self,
                g,
                cx,
                run.trim_end_matches('\n'),
                Style::body(g),
                (index, start),
                shown,
                0,
            );
            self.new_line();
            for n in 0..depth.min(((self.left - left) / 13.).ceil() as usize) {
                self.quote_bars
                    .push(within(dvec2(left + 13. * n as f64, top), 1., self.y - top));
            }
            if depth != 0 {
                self.y += 4.;
            }
            if self.y > self.limit {
                break;
            }
        }
        self.left = left;
        self.x = left;
    }

    fn new_line(&mut self) {
        self.x = self.left;
        self.y += LINE;
    }

    fn text(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        text: &str,
        style: Style,
        target: Option<Target>,
    ) {
        let whole = (self.right - self.left).max(1.);
        let pill = if style.spoiler { 8. } else { 0. };
        let font = style.font(g);
        let space_width = tags::measure(cx, font, " ");
        for (line, text) in text.split('\n').enumerate() {
            if line > 0 {
                self.new_line();
            }
            for word in text.split_inclusive(char::is_whitespace) {
                if self.y > self.limit {
                    return;
                }
                let text = word.trim_end_matches(char::is_whitespace);
                if !text.is_empty() {
                    let text_width = tags::measure(cx, font, text);
                    let split;
                    let pieces = if text_width + pill <= whole {
                        std::slice::from_ref(&text)
                    } else {
                        split = chrome::notice_lines(text, (whole - pill).max(1.), |part| {
                            tags::measure(cx, font, part)
                        });
                        &split
                    };
                    for &part in pieces {
                        let width = if part == text {
                            text_width
                        } else {
                            tags::measure(cx, font, part)
                        } + pill;
                        if self.x > self.left && self.x + width > self.right {
                            self.new_line();
                        }
                        if self.y > self.limit {
                            return;
                        }
                        let bounds = within(dvec2(self.x, self.y), width, LINE);
                        self.items.push(Piece {
                            bounds,
                            text: part.into(),
                            style,
                            target: target.clone(),
                        });
                        self.x += width;
                    }
                }
                let blank = word.len() > text.len();
                if blank && self.x > self.left {
                    self.x += space_width;
                }
            }
        }
    }

    pub(super) fn draw(
        self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        cut: f64,
        fade: bool,
        targets: &mut Vec<(Rect, Target)>,
    ) {
        g.surface.color = Vec4f::from_u32(g.palette().outline);
        for mut bounds in self.quote_bars {
            bounds.size.y = bounds.size.y.min(cut - bounds.pos.y);
            if bounds.size.y > 0. {
                g.surface.draw_abs(cx, bounds);
            }
        }
        for Piece {
            bounds,
            text,
            style,
            target,
        } in self.items
        {
            if bounds.pos.y + bounds.size.y > cut {
                continue;
            }
            let mut pos = bounds.pos;
            if style.spoiler {
                g.capsule.color = Vec4f::from_u32(g.palette().muted);
                g.capsule
                    .draw_abs(cx, within(pos + dvec2(0., 1.), bounds.size.x, LINE - 2.));
                pos.x += 4.;
            }
            let fade = if fade {
                fold_opacity(cut - bounds.pos.y)
            } else {
                1.
            };
            let mut color = Vec4f::from_u32(style.ink);
            color.w *= fade;
            let font = style.font(g);
            font.color = color;
            font.draw_abs(cx, pos, &text);
            if style.underline || style.strike {
                g.surface.color = color;
                let offset = if style.underline { 16. } else { 10. };
                g.surface
                    .draw_abs(cx, within(pos + dvec2(0., offset), bounds.size.x, 1.));
            }
            if let Some(target) = target {
                targets.push((bounds, target));
            }
        }
        g.info_label.color = Vec4f::from_u32(g.palette().foreground);
        g.info_value.color = Vec4f::from_u32(g.palette().muted_foreground);
    }
}

fn quote(mut line: &str) -> (usize, &str) {
    let mut depth = 0;
    while let Some(rest) = line.strip_prefix('>') {
        line = rest.strip_prefix([' ', '\t']).unwrap_or(rest);
        depth += 1;
    }
    (depth, line)
}

#[derive(Debug, PartialEq, Eq)]
enum Mark<'a> {
    Link(&'a str),
    Spoiler,
    Bold,
    Underline,
    Strike,
    Italic,
}

fn markup(text: &str) -> Option<(usize, &str, Mark<'_>)> {
    for (delimiter, mark) in [
        ("||", Mark::Spoiler),
        ("**", Mark::Bold),
        ("__", Mark::Underline),
        ("~~", Mark::Strike),
        ("*", Mark::Italic),
    ] {
        if let Some(rest) = text.strip_prefix(delimiter) {
            if let Some(end) = rest.find(delimiter).filter(|end| *end > 0) {
                let contents = &rest[..end];
                if mark == Mark::Spoiler || !contents.contains("\n\n") {
                    return Some((end + 2 * delimiter.len(), contents, mark));
                }
            }
        }
    }
    if let Some(link) = text.strip_prefix('[') {
        if let Some((caption, rest)) = link.split_once("](") {
            if let Some((url, _)) = rest.split_once(')') {
                if !caption.is_empty() && !caption.contains([']', '\n']) && valid_link(url) {
                    return Some((caption.len() + url.len() + 4, caption, Mark::Link(url)));
                }
            }
        }
    }
    if text.starts_with("https://") || text.starts_with("http://") {
        let end = text
            .find(|c: char| c.is_whitespace() || "<>)]".contains(c))
            .unwrap_or(text.len());
        let url = &text[..end];
        if valid_link(url) {
            return Some((end, url, Mark::Link(url)));
        }
    }
    None
}

fn inline(
    flow: &mut Flow,
    g: &mut Gallery,
    cx: &mut Cx2d,
    text: &str,
    style: Style,
    key: (usize, usize),
    shown: &HashSet<(usize, usize)>,
    depth: usize,
) {
    if depth >= 16 {
        flow.text(g, cx, text, style, None);
        return;
    }
    let mut offset = 0;
    while offset < text.len() && flow.y <= flow.limit {
        let remainder = &text[offset..];
        let next = remainder.char_indices().find_map(|(i, _)| {
            markup(&remainder[i..]).map(|(len, value, mark)| (i, len, value, mark))
        });
        let Some((start, len, contents, mark)) = next else {
            flow.text(g, cx, remainder, style, None);
            break;
        };
        flow.text(g, cx, &remainder[..start], style, None);
        let mut child = style;
        let mut target = None;
        let mut label = contents;
        match mark {
            Mark::Bold => child.strong = true,
            Mark::Italic => child.italic = true,
            Mark::Underline => child.underline = true,
            Mark::Strike => child.strike = true,
            Mark::Link(url) => {
                child.ink = g.palette().primary;
                target = Some(Target::Open {
                    url: url.into(),
                    id: (key.0, key.1 + offset + start),
                });
            }
            Mark::Spoiler => {
                child.spoiler = true;
                let id = (key.0, key.1 + offset + start);
                if !shown.contains(&id) {
                    target = Some(Target::Reveal(id));
                    label = "Spoiler";
                }
            }
        }
        if target.is_some() {
            flow.text(g, cx, label, child, target);
        } else {
            let within = start + (len - contents.len()) / 2;
            inline(
                flow,
                g,
                cx,
                contents,
                child,
                (key.0, key.1 + offset + within),
                shown,
                depth + 1,
            );
        }
        offset += start + len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_markup_parses_http_links_and_hides_spoiler_bodies_as_separate_tokens() {
        let text = "||secret\n\ntext|| [site](https://example.invalid/path) **bold**";
        let (first, content, style) = markup(text).unwrap();
        assert_eq!((content, style), ("secret\n\ntext", Mark::Spoiler));
        let (_, caption, style) = markup(text[first..].trim_start()).unwrap();
        assert_eq!(
            (caption, style),
            ("site", Mark::Link("https://example.invalid/path"))
        );
        assert!(markup("[unsafe](javascript:alert(1))").is_none());
        assert!(markup("[private](https://user@example.invalid/path)").is_none());
        assert!(markup("**two\n\nparagraphs**").is_none());
        assert_eq!(quote(">> nested"), (2, "nested"));
    }
}

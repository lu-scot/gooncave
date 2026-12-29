use super::explore::detail::{draw_missing_description, Comments, MarkdownFlow, MarkdownTarget};
use super::*;
use makepad_widgets::makepad_platform::OpenUrlInPlace;

const DESCRIPTION_FOLD: f64 = 64. * 16.;

enum SourceAction {
    Select(String),
    Fold,
    Reveal((usize, usize)),
    Open(String),
    Retry,
}

#[derive(Default)]
pub(super) struct SourceText {
    pub(super) result: Option<Result<Vec<gooncave_core::files::FileSourceText>, String>>,
    pub(super) retrying: bool,
    selected: Option<String>,
    expanded: bool,
    revealed: HashSet<(usize, usize)>,
    targets: Vec<(Rect, SourceAction)>,
}

impl SourceText {
    fn selected_index(&self, sources: &[gooncave_core::files::FileSourceText]) -> usize {
        selected_source(
            sources.iter().map(|s| s.source_url.as_str()),
            self.selected.as_deref(),
        )
        .unwrap_or(0)
    }

    pub(super) fn hit_at(&self, point: Vec2d) -> bool {
        self.targets
            .iter()
            .any(|(bounds, _)| bounds.contains(point))
    }

    /// Returns true when the description should be requested again.
    pub(super) fn tap(&mut self, cx: &mut Cx, point: Vec2d) -> bool {
        let Some((_, action)) = self.targets.iter().rev().find(|(r, _)| r.contains(point)) else {
            return false;
        };
        match action {
            SourceAction::Select(url) => {
                self.selected = Some(url.clone());
                self.expanded = false;
                self.revealed.clear();
            }
            SourceAction::Fold => self.expanded = !self.expanded,
            SourceAction::Reveal(id) => {
                self.revealed.insert(*id);
            }
            SourceAction::Open(url) => cx.open_url(url, OpenUrlInPlace::No),
            SourceAction::Retry => return true,
        }
        false
    }

    pub(super) fn draw(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        mut y: f64,
        width: f64,
    ) -> f64 {
        self.targets.clear();
        let sources = match &self.result {
            Some(Ok(sources)) if !sources.is_empty() => sources,
            Some(Err(_)) => {
                g.surface.color = Vec4f::from_u32(g.palette().outline);
                g.surface
                    .draw_abs(cx, chrome::rect(dvec2(left, y), width, 1.));
                g.info_title
                    .draw_abs(cx, dvec2(left, y + 18.), "DESCRIPTION");
                y += 49.;
                let (bottom, retry) =
                    draw_missing_description(g, cx, left, y, width, self.retrying);
                if let Some(bounds) = retry {
                    self.targets.push((bounds, SourceAction::Retry));
                }
                return bottom;
            }
            _ => return y,
        };
        g.surface.color = Vec4f::from_u32(g.palette().outline);
        g.surface
            .draw_abs(cx, chrome::rect(dvec2(left, y), width, 1.));
        g.info_title
            .draw_abs(cx, dvec2(left, y + 18.), "DESCRIPTION");
        y += 49.;
        let selected = self.selected_index(sources);
        let names: Vec<_> = sources
            .iter()
            .map(|source| (source.site_name.as_str(), source.source_url.as_str()))
            .collect();
        let (next_y, picks) = source_picks(g, cx, left, y, width, &names, selected);
        y = next_y;
        self.targets.extend(
            picks
                .into_iter()
                .map(|(bounds, url)| (bounds, SourceAction::Select(url))),
        );
        let source = &sources[selected];
        if let Some(title) = source
            .title
            .as_deref()
            .filter(|title| !title.trim().is_empty())
        {
            for line in chrome::notice_lines(title, width.max(1.), |line| {
                tags::measure(cx, &mut g.info_label, line)
            }) {
                g.info_label.draw_abs(cx, dvec2(left, y), line);
                y += 20.;
            }
            y += 8.;
        }
        if let Some(text) = source
            .description
            .as_deref()
            .filter(|text| !text.trim().is_empty())
        {
            let flow =
                MarkdownFlow::new(g, cx, dvec2(left, y), width, text, selected, &self.revealed);
            let height = flow.height();
            let folded = !self.expanded && height > DESCRIPTION_FOLD;
            let shown = if folded { DESCRIPTION_FOLD } else { height };
            cx.push_clip_rect(chrome::rect(dvec2(left, y), width, shown));
            let targets = flow.draw(g, cx, dvec2(0., 0.));
            cx.pop_clip_rect();
            for (bounds, target) in targets {
                if bounds.pos.y + bounds.size.y > y + shown {
                    continue;
                }
                let action = match target {
                    MarkdownTarget::Open { url, .. } => SourceAction::Open(url),
                    MarkdownTarget::Reveal(id) => SourceAction::Reveal(id),
                };
                self.targets.push((bounds, action));
            }
            y += shown;
            if height > DESCRIPTION_FOLD {
                let label = if self.expanded {
                    "Show less"
                } else {
                    "Show more"
                };
                let bounds = chrome::rect(
                    dvec2(left, y + 4.),
                    (tags::measure(cx, &mut g.empty_label, label) + 12.).min(width),
                    32.,
                );
                g.empty_label.color = Vec4f::from_u32(g.palette().primary);
                g.empty_label
                    .draw_abs(cx, bounds.pos + dvec2(0., 8.), label);
                self.targets.push((bounds, SourceAction::Fold));
                y += 36.;
            }
        }
        g.empty_label.color = Vec4f::from_u32(g.palette().foreground);
        y + 16.
    }
}

fn selected_source<'a>(
    urls: impl Iterator<Item = &'a str>,
    selected: Option<&str>,
) -> Option<usize> {
    let mut first = None;
    for (index, url) in urls.enumerate() {
        first.get_or_insert(index);
        if Some(url) == selected {
            return Some(index);
        }
    }
    first
}

fn source_picks(
    g: &mut Gallery,
    cx: &mut Cx2d,
    left: f64,
    mut y: f64,
    width: f64,
    sources: &[(&str, &str)],
    selected: usize,
) -> (f64, Vec<(Rect, String)>) {
    let mut picks = Vec::new();
    if sources.len() <= 1 {
        return (y, picks);
    }
    let mut x = left;
    for (index, (name, url)) in sources.iter().enumerate() {
        let same_site: Vec<_> = sources
            .iter()
            .enumerate()
            .filter(|(_, other)| other.0 == *name)
            .map(|(index, _)| index)
            .collect();
        let label = if same_site.len() > 1 {
            format!(
                "{} ({})",
                name,
                same_site.iter().position(|i| *i == index).unwrap_or(0) + 1
            )
        } else {
            (*name).to_owned()
        };
        let size = (tags::measure(cx, &mut g.empty_label, &label) + 20.).min(width);
        if x > left && x + size > left + width {
            x = left;
            y += 38.;
        }
        let bounds = chrome::rect(dvec2(x, y), size, 32.);
        g.capsule.color = Vec4f::from_u32(if index == selected {
            g.palette().primary
        } else {
            g.palette().muted
        });
        g.capsule.draw_abs(cx, bounds);
        g.empty_label.color = Vec4f::from_u32(if index == selected {
            g.palette().primary_foreground
        } else {
            g.palette().foreground
        });
        cx.push_clip_rect(bounds);
        g.empty_label
            .draw_abs(cx, bounds.pos + dvec2(10., 8.), &label);
        cx.pop_clip_rect();
        picks.push((bounds, (*url).to_owned()));
        x += size + 8.;
    }
    g.empty_label.color = Vec4f::from_u32(g.palette().foreground);
    (y + 44., picks)
}

#[derive(Default)]
pub(super) struct SourceComments {
    pub(super) result: Option<Result<gooncave_core::files::FileComments, String>>,
    pub(super) retrying: bool,
    selected: Option<String>,
    comments: Comments,
    picks: Vec<(Rect, String)>,
    active: bool,
}

impl SourceComments {
    pub(super) fn hit_at(&self, point: Vec2d) -> bool {
        self.active
            && (self.picks.iter().any(|(r, _)| r.contains(point)) || self.comments.hit_at(point))
    }

    pub(super) fn tap(&mut self, cx: &mut Cx, point: Vec2d) -> bool {
        if !self.active {
            return false;
        }
        if let Some((_, url)) = self.picks.iter().find(|(r, _)| r.contains(point)) {
            self.selected = Some(url.clone());
            self.comments = Comments::default();
            return false;
        }
        self.comments.tap(cx, point)
    }

    pub(super) fn draw(
        &mut self,
        g: &mut Gallery,
        cx: &mut Cx2d,
        left: f64,
        mut y: f64,
        width: f64,
        offline: bool,
    ) -> f64 {
        self.picks.clear();
        self.active = false;
        let sources = match &self.result {
            Some(Ok(result)) if result.supported => &result.sources,
            Some(Err(message)) => {
                self.active = true;
                return self.comments.draw_error(
                    g,
                    cx,
                    dvec2(left, y),
                    width,
                    message,
                    (offline, self.retrying),
                );
            }
            _ => return y,
        };
        let names: Vec<_> = sources
            .iter()
            .filter(|s| !s.comments.is_empty())
            .map(|s| (s.site_name.as_str(), s.source_url.as_str()))
            .collect();
        let Some(selected) =
            selected_source(names.iter().map(|(_, url)| *url), self.selected.as_deref())
        else {
            return y;
        };
        let source = sources
            .iter()
            .find(|s| s.source_url == names[selected].1)
            .unwrap();
        self.active = true;
        g.surface.color = Vec4f::from_u32(g.palette().outline);
        g.surface
            .draw_abs(cx, chrome::rect(dvec2(left, y), width, 1.));
        g.info_title.draw_abs(
            cx,
            dvec2(left, y + 18.),
            &format!("COMMENTS ({})", source.comments.len()),
        );
        y += 49.;
        let (next_y, picks) = source_picks(g, cx, left, y, width, &names, selected);
        self.picks = picks;
        self.comments
            .draw_body(g, cx, left, next_y, width, &source.comments)
    }
}

pub(super) type Rows = Vec<(&'static str, String)>;

pub(super) fn local_date_time(raw: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(raw)
        .map(|d| {
            let locale = ["LC_ALL", "LC_TIME", "LANG"]
                .into_iter()
                .filter_map(|k| std::env::var(k).ok())
                .find(|s| !s.is_empty())
                .unwrap_or_default();
            let pattern = if locale.starts_with("it") {
                "%d/%m/%Y, %H:%M:%S"
            } else {
                "%-m/%-d/%Y, %-I:%M:%S %p"
            };
            d.with_timezone(&chrono::Local).format(pattern).to_string()
        })
        .unwrap_or_else(|_| raw.into())
}

pub(super) fn rating_label(rating: &str, engine: &str) -> String {
    let lower = rating.to_lowercase();
    match lower.as_str() {
        "s" if engine == "danbooru" => "Sensitive".into(),
        "s" => "Safe".into(),
        "g" => "General".into(),
        "q" => "Questionable".into(),
        "e" => "Explicit".into(),
        other => {
            let mut chars = other.chars();
            chars
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(chars)
                .collect()
        }
    }
}

pub(super) fn format_duration(ms: i64) -> Option<String> {
    if ms <= 0 {
        return None;
    }
    let seconds = (ms as u64 + 500) / 1000;
    let minutes = seconds / 60;
    let prefix = if minutes >= 60 {
        format!("{}:{:02}", minutes / 60, minutes % 60)
    } else {
        minutes.to_string()
    };
    Some(format!("{prefix}:{:02}", seconds % 60))
}

pub(super) fn rows(
    file: &File,
    site: Option<&gooncave_core::files::FileSiteInfo>,
    stars: bool,
) -> Rows {
    let mut rows = Vec::new();
    if let Some(duration) = file.duration_ms.and_then(format_duration) {
        rows.push(("Duration:", duration));
    }
    let kind = file
        .path
        .rsplit(['/', '\\'])
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .filter(|(stem, ext)| !stem.is_empty() && !ext.is_empty())
        .map(|(_, ext)| ext.to_uppercase())
        .unwrap_or_else(|| file.media_type.clone().unwrap_or_else(|| "IMAGE".into()));
    rows.push(("Type:", kind));
    let hundredths = (file.size_bytes.unwrap_or_default().max(0) as u128 * 100 + 524288) / 1048576;
    let mut size = format!("{}.{:02} MB", hundredths / 100, hundredths % 100);
    if let (Some(w), Some(h)) = (file.width, file.height) {
        if w > 0 && h > 0 {
            size.push_str(&format!(" ({w}×{h})"));
        }
    }
    rows.push(("Size:", size));
    let raw = file
        .created_at
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("—");
    let date = local_date_time(raw);
    rows.push(("Added:", date));
    if let Some(site) = site {
        if let Some(uploader) = site.uploader.as_ref().filter(|value| !value.is_empty()) {
            rows.push(("Uploader:", uploader.clone()));
        }
        if let Some(date) = site.posted_at.as_ref().filter(|value| !value.is_empty()) {
            rows.push(("Posted:", local_date_time(date)));
        }
        if let Some(rating) = site.rating.as_ref().filter(|value| !value.is_empty()) {
            rows.push(("Rating:", rating_label(rating, &site.engine)));
        }
        for (label, value) in [("Score:", site.score), ("Favorites:", site.favorites)] {
            if let Some(value) = value.filter(|value| value.is_finite()) {
                rows.push((label, value.to_string()));
            }
        }
    }
    if stars {
        let mut count = file.stars.unwrap_or_default().to_string();
        if let Some(hours) =
            viewer_actions::cooldown(file.next_star_at.as_deref(), chrono::Utc::now())
        {
            count.push_str(&format!(" · can get a star again in {hours}h"));
        }
        rows.push(("Stars:", count));
    }
    rows
}

impl Detail {
    pub(super) fn offset(&self, frame: Rect, media: Rect) -> f64 {
        let info_height = if self.info.is_empty() {
            0.
        } else {
            self.info_height.max(37.4 + self.info.len() as f64 * 20.)
        };
        let end = media.pos.y
            + media.size.y
            + 16.
            + self.sections.height
            + self.source_text_height
            + self.tags_height
            + self.source_comments_height
            + info_height
            + 16.;
        self.scroll
            .clamp(0., (end - frame.pos.y - frame.size.y).max(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_matches_gallery_rounding_and_hours() {
        assert_eq!(format_duration(0), None);
        assert_eq!(format_duration(-1), None);
        assert_eq!(format_duration(59_500).as_deref(), Some("1:00"));
        assert_eq!(format_duration(3_661_000).as_deref(), Some("1:01:01"));
    }

    #[test]
    fn source_picker_handles_empty_and_removed_sources() {
        assert_eq!(selected_source([].into_iter(), Some("old")), None);
        assert_eq!(selected_source(["a", "b"].into_iter(), Some("b")), Some(1));
        assert_eq!(selected_source(["a"].into_iter(), Some("b")), Some(0));
    }

    #[test]
    fn source_selection_uses_url_and_falls_back_when_the_source_disappears() {
        let source = |url: &str| gooncave_core::files::FileSourceText {
            site_name: "Same site".into(),
            source_url: url.into(),
            title: None,
            description: None,
        };
        let sources = [
            source("https://example.test/1"),
            source("https://example.test/2"),
        ];
        let mut section = SourceText::default();
        assert_eq!(section.selected_index(&sources), 0);
        section.selected = Some(sources[1].source_url.clone());
        assert_eq!(section.selected_index(&sources), 1);
        assert_eq!(section.selected_index(&sources[..1]), 0);
    }
    #[test]
    fn saved_post_information_uses_provider_rating_and_appears_before_stars() {
        let file: File =
            serde_json::from_str(r#"{"id":"a","sha256":"a","path":"a.jpg","stars":2}"#).unwrap();
        let site: gooncave_core::files::FileSiteInfo = serde_json::from_str(
            r#"{"engine":"danbooru","uploader":"fixture","rating":"s","score":0,"favorites":3}"#,
        )
        .unwrap();
        assert_eq!(
            rows(&file, Some(&site), true),
            vec![
                ("Type:", "JPG".into()),
                ("Size:", "0.00 MB".into()),
                ("Added:", "—".into()),
                ("Uploader:", "fixture".into()),
                ("Rating:", "Sensitive".into()),
                ("Score:", "0".into()),
                ("Favorites:", "3".into()),
                ("Stars:", "2".into()),
            ],
        );
        assert_eq!(rating_label("s", "e621"), "Safe");
    }

    #[test]
    fn metadata_matches_gallery_units_and_missing_fields() {
        let mut file:File = serde_json::from_str(r#"{"id":"a","sha256":"b","path":"C:\\folder.name\\x.jPg","sizeBytes":131072,"width":480,"height":320,"createdAt":"invalid","stars":3}"#).unwrap();
        assert_eq!(
            rows(&file, None, false),
            vec![
                ("Type:", "JPG".into()),
                ("Size:", "0.13 MB (480×320)".into()),
                ("Added:", "invalid".into())
            ]
        );
        file.path = ".hidden".into();
        file.media_type = Some("VIDEO".into());
        file.duration_ms = Some(3599500);
        file.height = None;
        file.created_at = None;
        assert_eq!(
            rows(&file, None, true),
            vec![
                ("Duration:", "1:00:00".into()),
                ("Type:", "VIDEO".into()),
                ("Size:", "0.13 MB".into()),
                ("Added:", "—".into()),
                ("Stars:", "3".into())
            ]
        );
    }
}

use super::*;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    tag: String,
    canonical_tag: String,
    category: String,
    source: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Data {
    tags: Vec<Row>,
    implied: Vec<String>,
    favorite_sources: Vec<String>,
    #[serde(default)]
    favorite_source_links: Vec<sources::Favorite>,
}

#[derive(Debug)]
pub struct Panel {
    pub(super) links: Vec<sources::Favorite>,
    groups: Vec<(String, Vec<String>)>,
    sources: String,
    originals: BTreeMap<String, String>,
}

pub async fn load(db: &gooncave_core::db::Database, id: String) -> Result<Panel, String> {
    let value = gooncave_core::file_tags(db, id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("File not found")?;
    panel(db, value).await
}

async fn panel(
    db: &gooncave_core::db::Database,
    value: serde_json::Value,
) -> Result<Panel, String> {
    let mut data: Data = serde_json::from_value(value).map_err(|e| e.to_string())?;
    let ids: HashSet<_> = data
        .tags
        .iter()
        .map(|r| &r.source)
        .chain(&data.favorite_sources)
        .filter(|s| s.as_str() != "MANUAL")
        .collect();
    if !ids.is_empty() {
        let ids = serde_json::to_string(&ids).map_err(|e| e.to_string())?;
        let names=db.call(move |c|{
            let mut query=c.prepare("SELECT id,name FROM user_booru_sites WHERE user_id=?1 AND id IN (SELECT value FROM json_each(?2))")?;
            let rows=query.query_map([gooncave_core::db::OWNER_ID,&ids],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?)))?;
            Ok(rows.collect::<Result<HashMap<_,_>,_>>()?)
        }).await.map_err(|e|e.to_string())?;
        for source in data
            .tags
            .iter_mut()
            .map(|r| &mut r.source)
            .chain(&mut data.favorite_sources)
        {
            if let Some(name) = names.get(source) {
                source.clone_from(name);
            } else if source.len() == 36 && uuid::Uuid::try_parse(source).is_ok() {
                *source = "Unknown site".into();
            }
        }
    }
    Ok(group(data))
}

fn group(data: Data) -> Panel {
    let mut sources = Vec::new();
    for source in data
        .tags
        .iter()
        .map(|r| &r.source)
        .chain(&data.favorite_sources)
    {
        let label = source.to_lowercase();
        if !sources.contains(&label) {
            sources.push(label);
        }
    }
    let mut buckets = BTreeMap::<String, Vec<Row>>::new();
    for row in data.tags {
        let name = if row.canonical_tag.is_empty() {
            &row.tag
        } else {
            &row.canonical_tag
        };
        buckets.entry(name.clone()).or_default().push(row);
    }
    for name in data.implied {
        buckets.entry(name).or_default();
    }
    let mut originals = BTreeMap::new();
    let mut groups = BTreeMap::<String, Vec<String>>::new();
    for (name, members) in buckets {
        let category = members
            .iter()
            .min_by_key(|r| {
                (
                    r.source != "MANUAL",
                    r.tag != name,
                    r.category == "general",
                    &r.category,
                )
            })
            .map_or("general", |r| r.category.as_str());
        let category = if category.is_empty() {
            "other"
        } else {
            category
        };
        if !members.is_empty() {
            let mut names: Vec<_> = members.iter().map(|r| r.tag.as_str()).collect();
            names.sort_unstable();
            names.dedup();
            originals.insert(name.clone(), names.join(", "));
        }
        groups.entry(category.into()).or_default().push(name);
    }
    let groups = ordered_groups(groups);
    Panel {
        links: data.favorite_source_links,
        originals,
        groups,
        sources: if sources.is_empty() {
            "none".into()
        } else {
            sources.join(", ")
        },
    }
}

pub(super) fn palette(category: &str, colors: crate::appearance::Palette) -> (u32, u32, u32) {
    let (fill, ink, light_heading) = crate::appearance::tag_colors(category);
    (fill, ink, if colors.dark { fill } else { light_heading })
}

pub(super) fn ordered_groups(groups: BTreeMap<String, Vec<String>>) -> Vec<(String, Vec<String>)> {
    let mut groups: Vec<_> = groups.into_iter().collect();
    let order = [
        "artist",
        "character",
        "copyright",
        "species",
        "general",
        "meta",
        "lore",
        "invalid",
        "other",
    ];
    groups.sort_by_key(|(category, _)| {
        order
            .iter()
            .position(|c| category == c)
            .unwrap_or(order.len())
    });
    groups
}

#[derive(Clone, Copy, Default)]
pub(super) struct Badges {
    subscribed: bool,
    blocked: bool,
}

impl Badges {
    pub(super) fn for_tag(
        tag: &str,
        subscriptions: &HashSet<String>,
        blacklist: &HashSet<String>,
    ) -> Self {
        let name = gooncave_core::normalize_tag(tag);
        Self {
            subscribed: subscriptions.contains(&name),
            blocked: blacklist.contains(&name),
        }
    }

    pub(super) fn width(&self) -> f64 {
        16. * f64::from(u8::from(self.subscribed) + u8::from(self.blocked))
    }

    pub(super) fn draw(
        &self,
        cx: &mut Cx2d,
        user_round: &mut DrawSvg,
        ban: &mut DrawSvg,
        bounds: Rect,
        ink: u32,
    ) {
        let right = bounds.pos + dvec2(bounds.size.x, (bounds.size.y - 12.) / 2.);
        if self.subscribed {
            chrome::glyph(
                cx,
                user_round,
                right - dvec2(self.width() + 4., 0.),
                12.,
                ink,
            );
        }
        if self.blocked {
            chrome::glyph(cx, ban, right - dvec2(20., 0.), 12., ink);
        }
    }
}

pub(super) fn measure(cx: &mut Cx2d, font: &mut DrawText, s: &str) -> f64 {
    font.layout(cx, 0., 0., None, false, Align::default(), s)
        .size_in_lpxs
        .width as f64
}

pub(super) fn draw(
    cx: &mut Cx2d,
    colors: crate::appearance::Palette,
    panel: Option<&Result<Panel, String>>,
    editor: &mut Editor,
    blacklist: &HashSet<String>,
    ban: &mut DrawSvg,
    subscriptions: &HashSet<String>,
    user_round: &mut DrawSvg,
    pencil: &mut DrawSvg,
    refresh_icon: &mut DrawSvg,
    form: Form,
    button: &mut DrawText,
    pos: Vec2d,
    width: f64,
    title: &mut DrawText,
    label: &mut DrawText,
    value: &mut DrawText,
    pill: &mut DrawColor,
) -> f64 {
    editor.targets.clear();
    if editor.editing {
        pill.color = Vec4f::from_u32(colors.primary & 0xffffff2e);
        pill.draw_abs(cx, form.edit);
    }
    chrome::glyph(
        cx,
        pencil,
        form.edit.pos + dvec2(6., 6.),
        16.,
        if editor.editing {
            colors.primary
        } else {
            colors.muted_foreground
        },
    );
    chrome::glyph(
        cx,
        refresh_icon,
        form.refresh().pos + dvec2(6., 6.),
        16.,
        if editor.pending {
            colors.muted_foreground & 0xffffff80
        } else {
            colors.muted_foreground
        },
    );
    title.draw_abs(cx, pos + dvec2(0., 5.), "TAGS");
    pill.color = Vec4f::from_u32(colors.muted);
    if editor.focused {
        pill.color = Vec4f::from_u32(colors.primary);
        pill.draw_abs(
            cx,
            Rect {
                pos: form.input.pos - dvec2(2., 2.),
                size: form.input.size + dvec2(4., 4.),
            },
        );
        pill.color = Vec4f::from_u32(colors.muted);
    }
    pill.draw_abs(cx, form.input);
    pill.draw_abs(cx, form.add);
    button.draw_abs(
        cx,
        form.add.pos + dvec2(13., 10.),
        if editor.pending { "…" } else { "Add" },
    );
    let mut y = form.add.pos.y - pos.y + 40.;
    if editor.pending || editor.updated {
        value.draw_abs(
            cx,
            pos + dvec2(0., y + 3.),
            if editor.pending {
                "Updating tags…"
            } else {
                "Tags updated."
            },
        );
        y += 28.;
    }
    if let Some(message) = &editor.error {
        for line in chrome::notice_lines(message, width, |s| measure(cx, value, s)) {
            value.draw_abs(cx, pos + dvec2(0., y + 3.), line);
            y += 20.;
        }
    }
    let panel = match panel {
        Some(Ok(p)) => p,
        other => {
            let message = match other {
                Some(Err(e)) => format!("Cannot load tags: {e}"),
                _ => "Loading…".into(),
            };
            for line in chrome::notice_lines(&message, width, |s| measure(cx, value, s)) {
                value.draw_abs(cx, pos + dvec2(0., y + 3.), line);
                y += 20.;
            }
            return y + 33.;
        }
    };
    if panel.groups.is_empty() {
        value.draw_abs(cx, pos + dvec2(0., y + 3.), "No tags yet.");
        y += 28.;
    }
    for (category, tags) in &panel.groups {
        let (bg, fg, heading) = palette(category, colors);
        label.color = Vec4f::from_u32(heading);
        label.draw_abs(cx, pos + dvec2(0., y + 3.), &category.to_uppercase());
        y += 24.;
        pill.color = Vec4f::from_u32(bg);
        value.color = Vec4f::from_u32(fg);
        let mut x = 0.;
        for tag in tags {
            let removable = editor.editing && panel.originals.contains_key(tag);
            let marks = if editor.editing {
                Badges::default()
            } else {
                Badges::for_tag(tag, subscriptions, blacklist)
            };
            let badges = marks.width();
            let extra = if removable { 22. } else { 0. };
            for (i, part) in
                chrome::notice_lines(tag, width - 16. - extra - badges, |s| measure(cx, value, s))
                    .into_iter()
                    .enumerate()
            {
                let inset = if i == 0 { extra } else { 0. };
                let w = measure(cx, value, part) + 16. + inset + badges;
                if x > 0. && x + w > width {
                    x = 0.;
                    y += 32.;
                }
                let origin = pos + dvec2(x, y);
                pill.draw_abs(
                    cx,
                    Rect {
                        pos: origin,
                        size: dvec2(w, 24.),
                    },
                );
                if !editor.editing {
                    editor.targets.push((
                        Rect {
                            pos: origin,
                            size: dvec2(w, 24.),
                        },
                        tag.clone(),
                        category == "artist",
                    ));
                    marks.draw(
                        cx,
                        user_round,
                        ban,
                        Rect {
                            pos: origin,
                            size: dvec2(w, 24.),
                        },
                        fg,
                    );
                }
                if inset > 0. {
                    editor.targets.push((
                        Rect {
                            pos: origin,
                            size: dvec2(26., 24.),
                        },
                        tag.clone(),
                        category == "artist",
                    ));
                    value.draw_abs(cx, origin + dvec2(9., 3.), "×");
                }
                value.draw_abs(cx, origin + dvec2(8. + inset, 3.), part);
                x += w + 8.;
            }
        }
        y += 32.;
    }
    label.color = Vec4f::from_u32(colors.foreground);
    value.color = Vec4f::from_u32(colors.muted_foreground);
    label.draw_abs(cx, pos + dvec2(0., y + 3.), "Sources:");
    let mut x = measure(cx, label, "Sources:") + 4.;
    for line in chrome::notice_lines(&panel.sources, width - x, |s| measure(cx, value, s)) {
        value.draw_abs(cx, pos + dvec2(x, y + 3.), line);
        y += 20.;
        x = 0.;
    }
    y + 33.
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn badges_reserve_space_for_both_normalized_states() {
        let names = HashSet::from(["test_artist".to_owned()]);
        let empty = HashSet::new();
        assert_eq!(Badges::for_tag("other", &names, &names).width(), 0.);
        assert_eq!(Badges::for_tag("TEST_ARTIST", &names, &empty).width(), 16.);
        assert_eq!(Badges::for_tag("test_artist", &empty, &names).width(), 16.);
        assert_eq!(Badges::for_tag("TEST_ARTIST", &names, &names).width(), 32.);
    }
    #[test]
    fn manual_categories_win_and_implications_do_not_duplicate_aliases() {
        let row = |tag: &str, category: &str, source: &str| Row {
            tag: tag.into(),
            category: category.into(),
            source: source.into(),
            canonical_tag: "sun".into(),
        };
        let result = group(Data {
            tags: vec![
                row("sun", "general", "SITE"),
                row("sun", "character", "site"),
                row("sol", "artist", "MANUAL"),
            ],
            implied: vec!["sun".into(), "day".into()],
            favorite_source_links: vec![],
            favorite_sources: vec!["site".into(), "EXTRA".into()],
        });
        assert_eq!(result.originals["sun"], "sol, sun");
        assert!(!result.originals.contains_key("day"));
        assert_eq!(result.sources, "site, manual, extra");
        assert_eq!(
            result.groups,
            vec![
                ("artist".into(), vec!["sun".into()]),
                ("general".into(), vec!["day".into()])
            ]
        );
    }
}

#[derive(Default)]
pub(super) struct Editor {
    editing: bool,
    targets: Vec<(Rect, String, bool)>,
    pub remove: Option<String>,
    pub focused: bool,
    pub submit: bool,
    pub pending: bool,
    refresh: bool,
    pub refreshing: bool,
    pub updated: bool,
    pub error: Option<String>,
    pub clear: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Form {
    edit: Rect,
    input: Rect,
    category: Rect,
    pub add: Rect,
}

impl Form {
    fn refresh(&self) -> Rect {
        Rect {
            pos: self.edit.pos + dvec2(32., 0.),
            size: self.edit.size,
        }
    }
    pub fn new(media: Rect) -> Self {
        let start = media.pos + dvec2(0., media.size.y + 52.);
        let width = media.size.x;
        let mut next = start;
        let mut place = |w: f64| {
            let w = w.min(width);
            if next.x + w > start.x + width {
                next = dvec2(start.x, next.y + 40.);
            }
            let rect = Rect {
                pos: next,
                size: dvec2(w, 32.),
            };
            next.x += w + 8.;
            rect
        };
        Self {
            edit: Rect {
                pos: start + dvec2(49.53125, -36.),
                size: dvec2(28., 28.),
            },
            input: place(220.),
            category: place(160.),
            add: place(48.75),
        }
    }
}

impl Detail {
    pub(super) fn tag_form(&self, mut media: Rect) -> Form {
        media.pos.y += self.sections.height + self.source_text_height;
        Form::new(media)
    }

    pub(super) fn tap_tags(&mut self, media: Rect, point: Vec2d) {
        let form = self.tag_form(media);
        if form.add.contains(point) {
            self.editor.submit = true;
        } else if form.refresh().contains(point) && !self.editor.pending {
            self.editor.refresh = true;
        } else if form.edit.contains(point) {
            self.editor.editing = !self.editor.editing;
        } else if !self.editor.pending {
            let target = self
                .editor
                .targets
                .iter()
                .find(|(r, _, _)| r.contains(point));
            if let Some((_, name, artist)) = target {
                if self.editor.editing {
                    self.editor.remove = Some(name.clone());
                } else {
                    self.tag_menu = Some(tag_menu::Menu::new(name.clone(), *artist));
                }
            }
        }
    }
    pub(super) fn removal_names(&self) -> Option<&str> {
        self.tags
            .as_ref()?
            .as_ref()
            .ok()?
            .originals
            .get(self.editor.remove.as_ref()?)
            .map(String::as_str)
    }
}

impl Gallery {
    pub(super) fn removing_tag(&self) -> bool {
        self.detail
            .as_ref()
            .and_then(Detail::removal_names)
            .is_some()
    }
    pub(super) fn removal_event(&mut self, cx: &mut Cx, event: &Event) {
        use chrome::prompt::PromptAction;
        if !self.removing_tag() {
            return;
        }
        let apply = matches!(event,Event::Actions(a) if PromptAction::Apply.clicked(a));
        if !apply
            && !dismiss_requested(event)
            && !matches!(event,Event::Actions(a) if PromptAction::Cancel.clicked(a))
        {
            return;
        }
        self.dialog = None;
        let d = self.detail.as_mut().unwrap();
        let name = d.editor.remove.take().unwrap();
        if apply {
            d.editor.updated = false;
            d.editor.pending = true;
            d.editor.error = None;
            let req = Request::RemoveTag(d.generation, self.files[d.index].id.clone(), name);
            self.request(cx, req);
        }
        self.area.redraw(cx);
    }
}

pub(super) async fn refresh(db: &gooncave_core::db::Database, id: String) -> Result<Panel, String> {
    gooncave_core::refresh_file_tags(db, &id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or("File not found")?;
    load(db, id).await
}

pub(super) async fn remove(
    db: &gooncave_core::db::Database,
    id: String,
    name: &str,
) -> Result<Panel, String> {
    let value = gooncave_core::suppress_file_tags(db, id, &[name])
        .await
        .map_err(|e| e.to_string())?
        .ok_or("File not found")?;
    panel(db, value).await
}

impl App {
    pub(super) fn manual_events(&mut self, cx: &mut Cx, event: &Event, g: &mut Gallery) {
        let frame = g.area.rect(cx);
        let input = self.ui.text_input(cx, ids!(manual_tag));
        let category = self.ui.drop_down(cx, ids!(manual_category));
        let generation = g.detail.as_ref().map(|d| d.generation);
        if self.manual_generation != generation {
            self.manual_generation = generation;
            input.set_text(cx, "");
            if generation.is_some() {
                style_field(cx, input.clone(), g.palette());
                style_dropdown(cx, category.clone(), g.palette());
                category.set_labels(
                    cx,
                    gooncave_core::MANUAL_CATEGORIES
                        .iter()
                        .map(|s| s.to_string())
                        .collect(),
                );
                category.set_selected_item(cx, 0);
            }
        }
        let form = g
            .detail
            .as_ref()
            .filter(|d| {
                g.welcome.appearance.shows(Section::Tags)
                    && !g.explore.open
                    && !g.settings.open
                    && !g.trash.busy()
                    && !d.fullscreen
                    && d.editor.remove.is_none()
                    && d.tag_menu.is_none()
                    && d.sources.is_none()
            })
            .map(|d| d.tag_form(d.layout(frame, &g.files[d.index]).media));
        if self.manual_rect != form {
            self.manual_rect = form;
            for (bar, r) in [
                (self.ui.view(cx, ids!(manual_bar)), form.map(|f| f.input)),
                (
                    self.ui.view(cx, ids!(category_bar)),
                    form.map(|f| f.category),
                ),
            ] {
                bar.set_visible(cx, r.is_some());
                if let Some(r) = r {
                    bar.set_walk(
                        cx,
                        Walk {
                            abs_pos: Some(r.pos),
                            width: Size::Fixed(r.size.x),
                            height: Size::Fixed(r.size.y),
                            ..Default::default()
                        },
                    );
                }
            }
            if form.is_none() {
                cx.set_key_focus(g.area);
            }
        }
        let Some(d) = g.detail.as_mut() else { return };
        let focused = self.ui.widget(cx, ids!(manual_tag)).key_focus(cx);
        if d.editor.focused != focused {
            d.editor.focused = focused;
            g.area.redraw(cx);
        }
        if let Some(old) = d.editor.clear.take() {
            if input.text() == old {
                input.set_text(cx, "");
            }
        }
        if std::mem::take(&mut d.editor.refresh) && !d.editor.pending {
            d.editor.refreshing = true;
            d.editor.pending = true;
            d.editor.updated = false;
            d.editor.error = None;
            let request = Request::RefreshTags(d.generation, g.files[d.index].id.clone());
            g.request(cx, request);
            g.area.redraw(cx);
            return;
        }
        let submit = std::mem::take(&mut d.editor.submit)
            || matches!(event,Event::Actions(a) if input.returned(a).is_some());
        if form.is_some() && submit && !d.editor.pending {
            let text = input.text();
            if text.trim().is_empty() {
                return;
            }
            d.editor.updated = false;
            d.editor.pending = true;
            d.editor.error = None;
            let request = Request::AddTag(
                d.generation,
                g.files[d.index].id.clone(),
                text,
                category.selected_label(),
            );
            g.request(cx, request);
            g.area.redraw(cx);
        }
    }
}

#[test]
fn category_headings_contrast_with_the_page_without_changing_the_badge() {
    let appearance = crate::appearance::Appearance::default();
    for category in [
        "artist",
        "character",
        "copyright",
        "species",
        "lore",
        "invalid",
        "meta",
        "unknown",
    ] {
        let (fill, ink, dark_heading) = palette(category, appearance.palette(true));
        let (light_fill, light_ink, light_heading) = palette(category, appearance.palette(false));
        assert_eq!((fill, ink), (light_fill, light_ink));
        for shift in [8u32, 16, 24] {
            let channel = |color: u32| (color >> shift) & 255;
            assert!(channel(light_heading) < channel(dark_heading), "{category}");
            assert!(channel(ink) < channel(fill), "{category}");
        }
    }
}

#[test]
fn editor_wraps_only_controls_that_do_not_fit() {
    let form = |width| {
        Form::new(Rect {
            pos: dvec2(16., 12.),
            size: dvec2(width, 240.),
        })
    };
    let phone = form(358.);
    assert_eq!(phone.category.pos, dvec2(16., 344.));
    assert_eq!(phone.add.pos, dvec2(184., 344.));
    assert_eq!(form(400.).category.pos.y, 304.);
    assert_eq!(form(400.).add.pos.y, 344.);
    assert_eq!(form(968.).add.pos, dvec2(412., 304.));
    assert_eq!(form(150.).add.pos.y, 384.);
}

#[tokio::test]
async fn removal_updates_only_the_selected_file_and_manual_readd_restores_it() {
    use gooncave_core::{add_manual_tag, db::Database};
    let root = tempfile::tempdir().unwrap();
    let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
    for width in [32, 64] {
        ::image::RgbImage::new(width, 64)
            .save(db.library().root.join(format!("{width}.png")))
            .unwrap();
    }
    gooncave_core::library::scan(&db).await.unwrap();
    let files = crate::library::page(&db, Default::default(), 0)
        .await
        .unwrap()
        .files;
    for file in &files {
        assert!(add_manual_tag(&db, file.id.clone(), "forest", "general")
            .await
            .unwrap());
    }
    let id = files[0].id.clone();
    let other = files[1].id.clone();
    assert!(refresh(&db, id.clone())
        .await
        .unwrap()
        .originals
        .contains_key("forest"));
    assert!(refresh(&db, "missing".into()).await.is_err());
    let panel = remove(&db, id.clone(), "forest").await.unwrap();
    assert!(panel.groups.is_empty());
    assert!(load(&db, id.clone()).await.unwrap().groups.is_empty());
    assert!(load(&db, other)
        .await
        .unwrap()
        .originals
        .contains_key("forest"));
    assert!(add_manual_tag(&db, id.clone(), "forest", "artist")
        .await
        .unwrap());
    assert_eq!(load(&db, id).await.unwrap().groups[0].0, "artist");
    assert!(remove(&db, "missing".into(), "forest").await.is_err());
}

#[tokio::test]
async fn sources_resolve_local_sites_and_hide_unknown_synced_ids_after_removal() {
    use gooncave_core::db::{Database, OWNER_ID};
    let root = tempfile::tempdir().unwrap();
    let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
    ::image::RgbImage::new(32, 32)
        .save(db.library().root.join("test.png"))
        .unwrap();
    gooncave_core::library::scan(&db).await.unwrap();
    let id = crate::library::page(&db, Default::default(), 0)
        .await
        .unwrap()
        .files
        .remove(0)
        .id;
    db.call(|c|{
        let site="11111111-2222-3333-4444-555555555555";
        c.execute("INSERT INTO user_booru_sites (id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at)
            VALUES (?1,?2,'Art Archive','e621','https://example.invalid',0,1,0,'now','now')",[site,OWNER_ID])?;
        for (tag,source) in [("a",site),("b","aaaaaaaa-2222-3333-4444-555555555555"),("c","E621")]{
            c.execute("INSERT INTO file_tags(file_id,tag,canonical_tag,category,source,created_at,updated_at)
                SELECT id,?1,?1,'general',?2,'now','now' FROM files",[tag,source])?;
        }
        c.execute("INSERT INTO favorite_items(user_id,provider,remote_id,file_path,created_at,updated_at)
            SELECT ?1,?2,'1',path,'now','now' FROM files",[OWNER_ID,site])?;
        Ok(())
    }).await.unwrap();
    assert_eq!(
        load(&db, id.clone()).await.unwrap().sources,
        "art archive, unknown site, e621"
    );
    assert_eq!(
        remove(&db, id, "a").await.unwrap().sources,
        "unknown site, e621, art archive"
    );
}

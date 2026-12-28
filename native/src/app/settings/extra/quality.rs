use super::*;
use crate::app::info::local_date_time;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::app) struct Quality {
    pictures: u64,
    compared: u64,
    state: String,
    next_round_at: Option<i64>,
    waiting_for_wifi: bool,
    outcomes: HashMap<String, u64>,
    recent: Vec<Replacement>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Replacement {
    before: Option<CopyInfo>,
    after: Option<CopyInfo>,
    provider: Option<String>,
    replaced_at: String,
    file_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct CopyInfo {
    width: u64,
    height: u64,
    extension: String,
    bytes: u64,
}

fn describe(copy: Option<&CopyInfo>) -> String {
    copy.map_or_else(
        || "unknown".into(),
        |c| {
            format!(
                "{}×{} {} {}",
                c.width,
                c.height,
                c.extension.to_uppercase(),
                format_bytes(c.bytes)
            )
        },
    )
}

impl Quality {
    fn status(&self) -> String {
        let state = match self.state.as_str() {
            "checking" => "Comparing a post now.".to_owned(),
            "waiting" => "Waits until the app is not in use, then compares.".to_owned(),
            "idle" if self.waiting_for_wifi => "Videos and GIFs wait for Wi-Fi.".to_owned(),
            _ => self
                .next_round_at
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map(|t| {
                    format!(
                        "All compared. Looks for new posts {}.",
                        local_date_time(&t.to_rfc3339())
                    )
                })
                .unwrap_or_else(|| "Starting.".into()),
        };
        format!(
            "{state} {} of {} files compared at least once.",
            self.compared, self.pictures
        )
    }

    pub(in crate::app) fn file_id(&self, index: usize) -> Option<String> {
        self.recent.get(index)?.file_id.clone()
    }
}

const OUTCOMES: &[(&str, &str)] = &[
    ("replaced", "Replaced"),
    ("not-better", "Not better"),
    ("other-picture", "Another picture"),
    ("other-format", "Another format"),
    ("other-length", "Another length"),
    ("other-sound", "Another sound"),
    ("unavailable", "Post unavailable"),
    ("no-size", "Site gives no size"),
    ("queued", "Better copy waiting to download"),
    ("failed", "Failed, retried after a day"),
];

#[derive(Default)]
pub(super) struct Layout {
    pub height: f64,
    lines: Vec<(Vec2d, String, u32)>,
    bar: Option<(f64, f64)>,
    links: Vec<(Rect, usize)>,
}

impl Layout {
    pub(super) fn new(
        cx: &mut Cx2d,
        font: &mut DrawText,
        width: f64,
        result: &Result<Box<Quality>, String>,
        colors: crate::appearance::Palette,
    ) -> Self {
        let mut layout = Self::default();
        let mut text = |panel: &mut Self, message: &str, color, space| {
            for line in wrap(cx, font, message, space) {
                panel
                    .lines
                    .push((dvec2(0., panel.height), line.to_owned(), color));
                panel.height += DESCRIPTION_HEIGHT;
            }
        };
        let q = match result {
            Ok(q) => q,
            Err(error) => {
                text(
                    &mut layout,
                    &format!("Cannot read the progress: {error}"),
                    colors.destructive,
                    width,
                );
                layout.height += ROW_PAD;
                return layout;
            }
        };
        text(
            &mut layout,
            "Best quality progress",
            colors.foreground,
            width,
        );
        layout.height += 4.;
        text(&mut layout, &q.status(), colors.muted_foreground, width);
        if q.pictures > 0 {
            layout.bar = Some((
                layout.height + 8.,
                (q.compared as f64 / q.pictures as f64).min(1.),
            ));
            layout.height += 20.;
        }
        layout.height += 8.;
        for &(key, label) in OUTCOMES {
            let at = layout.height;
            text(&mut layout, label, colors.foreground, width * 0.5 - 6.);
            layout.lines.push((
                dvec2(width * 0.5 + 6., at),
                q.outcomes.get(key).copied().unwrap_or_default().to_string(),
                colors.foreground,
            ));
            layout.height += 2.;
        }
        if !q.recent.is_empty() {
            layout.height += 12.;
            text(&mut layout, "Latest replacements", colors.foreground, width);
        }
        for (index, item) in q.recent.iter().enumerate() {
            layout.height += 4.;
            let provider = item
                .provider
                .as_ref()
                .map(|name| format!(", from {name}"))
                .unwrap_or_default();
            let top = layout.height;
            let link = item.file_id.is_some();
            text(
                &mut layout,
                &format!(
                    "{} → {}{provider}, {}.",
                    describe(item.before.as_ref()),
                    describe(item.after.as_ref()),
                    local_date_time(&item.replaced_at)
                ),
                colors.muted_foreground,
                if link { width - 52. } else { width },
            );
            if link {
                layout.height = layout.height.max(top + 32.);
                layout.links.push((
                    rect(dvec2(width - 48., top), 48., layout.height - top),
                    index,
                ));
            }
        }
        layout.height += ROW_PAD;
        layout
    }

    pub(super) fn draw(
        &self,
        gallery: &mut Gallery,
        cx: &mut Cx2d,
        bounds: Rect,
        actions: &mut Vec<(Rect, Action)>,
        focus: Option<usize>,
    ) {
        let colors = gallery.palette();
        let origin = bounds.pos + dvec2(52., bounds.size.y);
        for (at, text, color) in &self.lines {
            gallery.empty_label.color = Vec4f::from_u32(*color);
            gallery.empty_label.draw_abs(cx, origin + *at, text);
        }
        if let Some((y, portion)) = self.bar {
            let width = bounds.size.x - 72.;
            gallery.pill(cx, rect(origin + dvec2(0., y), width, 6.), colors.button);
            if portion > 0. {
                gallery.pill(
                    cx,
                    rect(origin + dvec2(0., y), width * portion, 6.),
                    colors.primary,
                );
            }
        }
        for (link, index) in &self.links {
            let hit = Rect {
                pos: origin + link.pos,
                size: link.size,
            };
            gallery.empty_label.color = Vec4f::from_u32(colors.primary);
            gallery
                .empty_label
                .draw_abs(cx, hit.pos + dvec2(6., 8.), "Open");
            if focus == Some(actions.len()) {
                gallery.focus_pill.draw_abs(cx, hit);
            }
            actions.push((hit, Action::OpenReplacement(*index)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn quality_status_reads_the_shared_worker_and_explains_metered_waits() {
        let root = tempfile::tempdir().unwrap();
        let db = gooncave_core::db::Database::open(
            &root.path().join("data"),
            &root.path().join("files"),
        )
        .unwrap();
        let mut progress: Quality =
            serde_json::from_value(gooncave_core::best_quality_progress(&db).await.unwrap())
                .unwrap();
        assert_eq!(progress.pictures, 0);
        assert!(OUTCOMES
            .iter()
            .all(|(key, _)| progress.outcomes.contains_key(*key)));
        progress.state = "idle".into();
        progress.waiting_for_wifi = true;
        assert!(progress.status().contains("Wi-Fi"));
        progress.state = "checking".into();
        assert!(progress.status().starts_with("Comparing"));
        assert_eq!(progress.file_id(0), None);
    }
}

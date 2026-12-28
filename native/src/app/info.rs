use super::*;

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

pub(super) fn rows(file: &File, stars: bool) -> Rows {
    let mut rows = Vec::new();
    if let Some(ms) = file.duration_ms.filter(|ms| *ms > 0) {
        let seconds = (ms as u64 + 500) / 1000;
        let minutes = seconds / 60;
        let prefix = if minutes >= 60 {
            format!("{}:{:02}", minutes / 60, minutes % 60)
        } else {
            minutes.to_string()
        };
        rows.push(("Duration:", format!("{prefix}:{:02}", seconds % 60)));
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
    if let Some(bytes) = file.size_bytes {
        let hundredths = (bytes.max(0) as u128 * 100 + 524288) / 1048576;
        let mut size = format!("{}.{:02} MB", hundredths / 100, hundredths % 100);
        if let (Some(w), Some(h)) = (file.width, file.height) {
            if w > 0 && h > 0 {
                size.push_str(&format!(" ({w}×{h})"));
            }
        }
        rows.push(("Size:", size));
    }
    let raw = file
        .created_at
        .as_deref()
        .filter(|s| !s.is_empty())
        .unwrap_or("—");
    let date = local_date_time(raw);
    rows.push(("Added:", date));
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
        let end = media.pos.y
            + media.size.y
            + 16.
            + self.tags_height
            + if self.info.is_empty() { 0. } else { 34.4 }
            + self.info.len() as f64 * 20.
            + 16.;
        self.scroll
            .clamp(0., (end - frame.pos.y - frame.size.y).max(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn metadata_matches_gallery_units_and_missing_fields() {
        let mut file:File = serde_json::from_str(r#"{"id":"a","sha256":"b","path":"C:\\folder.name\\x.jPg","sizeBytes":131072,"width":480,"height":320,"createdAt":"invalid","stars":3}"#).unwrap();
        assert_eq!(
            rows(&file, false),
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
            rows(&file, true),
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

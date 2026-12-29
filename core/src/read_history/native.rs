use super::*;
use crate::{ExplorePost, ExploreWindow};
use chrono::{DateTime, TimeDelta, Utc};
use serde::Deserialize;

#[derive(Clone, Debug)]
pub struct ExploreHistoryQuery {
    /// None selects every configured site. Empty selects only Library entries.
    pub site_ids: Option<Vec<String>>,
    /// The cursor returned by the previous page, if any.
    pub cursor: Option<String>,
    pub limit: usize,
    /// Tags every entry must have, separated by spaces or commas.
    pub tags: String,
    pub period: ExploreWindow,
}

impl Default for ExploreHistoryQuery {
    fn default() -> Self {
        Self {
            site_ids: None,
            cursor: None,
            limit: PAGE_SIZE,
            tags: String::new(),
            period: ExploreWindow::All,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreHistoryEntry {
    /// A Library entry uses site ID `library` and the file ID as its remote ID.
    #[serde(flatten)]
    pub post: ExplorePost,
    pub read_at: String,
    pub library_location: Option<String>,
    pub library_thumb_url: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExploreHistoryPage {
    #[serde(rename = "posts")]
    pub entries: Vec<ExploreHistoryEntry>,
    pub next_cursor: Option<String>,
}

fn period_start(period: ExploreWindow, now: DateTime<Utc>) -> Option<String> {
    let days = match period {
        ExploreWindow::Day => 1,
        ExploreWindow::Week => 7,
        ExploreWindow::Month => 30,
        ExploreWindow::Year => 365,
        ExploreWindow::All => return None,
    };
    Some((now - TimeDelta::days(days)).to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

pub async fn explore_history(
    db: &Database,
    query: &ExploreHistoryQuery,
) -> Result<ExploreHistoryPage> {
    let mut params = HashMap::from([
        ("limit".into(), query.limit.to_string()),
        ("tags".into(), query.tags.clone()),
    ]);
    if let Some(cursor) = &query.cursor {
        params.insert("cursor".into(), cursor.clone());
    }
    if let Some(site_ids) = &query.site_ids {
        params.insert("sites".into(), site_ids.join(","));
    }
    if let Some(since) = period_start(query.period, Utc::now()) {
        params.insert("since".into(), since);
    }
    let mut value = read_history_page(db, &params, true).await?;
    if let Some(posts) = value["posts"].as_array_mut() {
        for entry in posts
            .iter_mut()
            .filter(|entry| entry["siteId"] == LIBRARY_SITE)
        {
            entry["favoriteDeclined"] = json!(false);
        }
    }
    let mut page: ExploreHistoryPage = serde_json::from_value(value)
        .map_err(|error| Error::Storage(format!("Invalid Explore history response: {error}")))?;
    for entry in &mut page.entries {
        entry.post.library_location.clone_from(&entry.library_location);
    }
    explore::sign_native_files(db, page.entries.iter_mut().map(|entry| &mut entry.post)).await?;
    Ok(page)
}

/// Drops the read marks behind these `site:id` or `library:fileId` entries.
pub async fn remove_explore_history(db: &Database, entries: &[String]) -> Result<usize> {
    remove_entries(
        db,
        entries.len(),
        entries.iter().map(|key| Some(key.as_str())),
    )
    .await
}

/// Turning History off erases read posts and opened files in the same transaction.
pub async fn set_explore_history_enabled(db: &Database, enabled: bool) -> Result<()> {
    db.call(move |conn| {
        let tx = conn.transaction()?;
        crate::db::write_setting(&tx, crate::settings::READ_TRACKING_KEY, &json!(enabled))?;
        if !enabled {
            tx.execute(
                "DELETE FROM read_marks WHERE user_id = ?1 AND scope IN ('post', 'opened')",
                [OWNER_ID],
            )?;
        }
        tx.commit()?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_periods_are_fixed_utc_durations() {
        let now = DateTime::parse_from_rfc3339("2026-11-20T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        for (period, start) in [
            (ExploreWindow::Day, "2026-11-19T12:00:00.000Z"),
            (ExploreWindow::Week, "2026-11-13T12:00:00.000Z"),
            (ExploreWindow::Month, "2026-10-21T12:00:00.000Z"),
            (ExploreWindow::Year, "2025-11-20T12:00:00.000Z"),
        ] {
            assert_eq!(period_start(period, now).as_deref(), Some(start));
        }
        assert!(period_start(ExploreWindow::All, now).is_none());
    }
}

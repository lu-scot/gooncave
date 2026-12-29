use super::*;
use chrono::{DateTime, Utc};
use gooncave_core::{db::Database, file_providers, run_file_provider, source_threshold};
use serde::Deserialize;
use serde_json::Value;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(in crate::app) struct Favorite {
    source_url: String,
    site_name: String,
}

pub(super) struct Card {
    pub url: String,
    pub site: String,
    pub kind: String,
    pub detail: String,
}

pub(in crate::app) struct Report {
    pub(super) cards: Vec<Card>,
    /// None when the scans of the file cannot be read.
    pub(super) has_runs: Option<bool>,
    pub(super) status: Vec<String>,
    pub(super) next_search: Value,
    pub(in crate::app) error: Option<String>,
}

pub(super) fn next_scan(next: &Value, now: DateTime<Utc>) -> String {
    match next["state"].as_str() {
        Some("running") => "running now",
        Some("found") => "stopped (source found)",
        Some("stopped") => "retry limit reached. Search again manually",
        Some("off") => "off. Check automatic search in Settings → File sources",
        Some("away") => "off until the original is on this device",
        Some("scheduled") => {
            let Some(at) = next["at"]
                .as_str()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
            else {
                return "—".into();
            };
            let ms = (at.to_utc() - now).num_milliseconds();
            if ms <= 0 {
                return next["ahead"].as_u64().map_or_else(
                    || "waiting to search".into(),
                    |n| format!("queued, {n} ahead"),
                );
            }
            let secs = (ms + 999) / 1000;
            let (days, hours, minutes) = (secs / 86400, secs / 3600 % 24, secs / 60 % 60);
            let mut parts = Vec::new();
            if days > 0 {
                parts.push(format!("{days}d"));
            }
            if hours > 0 {
                parts.push(format!("{hours}h"));
            }
            if days == 0 && minutes > 0 {
                parts.push(format!("{minutes}m"));
            }
            if parts.is_empty() {
                "under 1m"
            } else {
                return format!("in {}", parts.join(" "));
            }
        }
        _ => "—",
    }
    .into()
}

fn cards(runs: &[Value], favorites: Vec<Favorite>) -> Vec<Card> {
    let valid = explore::detail::valid_link;
    let mut result = Vec::new();
    let mut completed = HashSet::new();
    for run in runs {
        let Some(provider) = run["provider"].as_str() else {
            continue;
        };
        if run["status"] != "COMPLETED" || !completed.insert(provider) {
            continue;
        }
        let Some(threshold) = source_threshold(provider) else {
            continue;
        };
        let items = run["results"]
            .as_array()
            .filter(|v| !v.is_empty())
            .map(Vec::as_slice)
            .unwrap_or_else(|| std::slice::from_ref(run));
        for item in items {
            let Some(url) = item["sourceUrl"].as_str().filter(|url| valid(url)) else {
                continue;
            };
            if favorites.iter().any(|f| f.source_url == url) {
                continue;
            }
            let score = item["score"].as_f64().or_else(|| {
                if provider == "FLUFFLE" {
                    item["distance"].as_f64()
                } else {
                    None
                }
            });
            let Some(score) = score.filter(|s| *s >= threshold) else {
                continue;
            };
            let host = url
                .split_once("://")
                .unwrap()
                .1
                .split(['/', '?', '#'])
                .next()
                .unwrap_or(provider)
                .trim_start_matches("www.");
            let name = item["sourceName"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| match host {
                    "e621.net" => "e621",
                    h if h.ends_with(".e621.net") => "e621",
                    "danbooru.donmai.us" => "danbooru",
                    "rule34.xxx" | "api.rule34.xxx" => "rule34",
                    _ => host,
                });
            result.push(Card {
                url: url.into(),
                site: name.into(),
                kind: provider.into(),
                detail: format!("score {score}"),
            });
        }
    }
    result.extend(
        favorites
            .into_iter()
            .filter(|f| valid(&f.source_url))
            .map(|f| Card {
                url: f.source_url,
                site: f.site_name,
                kind: "FAVORITED POST".into(),
                detail: "Open post".into(),
            }),
    );
    result
}

pub(in crate::app) async fn load(
    db: &Database,
    id: String,
    links: Option<Vec<Favorite>>,
    ahead: bool,
    scan: bool,
) -> Report {
    let mut errors = Vec::new();
    if scan {
        let (sauce, fluffle) = tokio::join!(
            run_file_provider(db, &id, "SAUCENAO"),
            run_file_provider(db, &id, "FLUFFLE")
        );
        for outcome in [sauce, fluffle] {
            match outcome {
                Err(e) => errors.push(e.to_string()),
                Ok(None) => errors.push("File not found.".into()),
                Ok(Some(_)) => {}
            }
        }
    }
    let favorites = match links {
        Some(links) => links,
        None => match gooncave_core::file_tags(db, id.clone()).await {
            Ok(Some(mut data)) => serde_json::from_value(data["favoriteSourceLinks"].take())
                .unwrap_or_else(|e| {
                    errors.push(e.to_string());
                    vec![]
                }),
            Ok(None) => {
                errors.push("File not found.".into());
                vec![]
            }
            Err(e) => {
                errors.push(e.to_string());
                vec![]
            }
        },
    };
    let data = match file_providers(db, id, ahead).await {
        Ok(Some(data)) => data,
        Ok(None) => {
            errors.push("File not found.".into());
            Value::Null
        }
        Err(e) => {
            errors.push(e.to_string());
            Value::Null
        }
    };
    let runs = data["providers"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let next = &data["nextSearch"];
    let latest = runs
        .iter()
        .filter_map(|r| {
            r["completedAt"]
                .as_str()
                .or_else(|| r["createdAt"].as_str())
        })
        .filter_map(|s| DateTime::parse_from_rfc3339(s).ok())
        .max();
    let last = if data.is_null() {
        "—".into()
    } else if runs.is_empty() {
        "never run yet".into()
    } else {
        format!(
            "last run {}",
            latest.map_or_else(|| "—".into(), |d| info::local_date_time(&d.to_rfc3339()))
        )
    };
    let mut status = vec![format!("Provider scans: {last}")];
    let missing: Vec<_> = ["SAUCENAO", "FLUFFLE"]
        .into_iter()
        .filter(|p| !runs.iter().any(|r| r["provider"] == *p))
        .collect();
    if !data.is_null() && next["state"] != "found" && !missing.is_empty() {
        status.push(format!("Missing: {}", missing.join(", ")));
    }
    Report {
        has_runs: (!data.is_null()).then_some(!runs.is_empty()),
        cards: cards(runs, favorites),
        status,
        next_search: next.clone(),
        error: (!errors.is_empty()).then(|| errors.join(" ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn most_recent_successful_scan_keeps_confident_links_and_defers_to_favorites() {
        let runs = json!([
            {"provider":"FLUFFLE","status":"FAILED"},
            {"provider":"FLUFFLE","status":"COMPLETED","results":[
                {"sourceUrl":"https://a.test/1","distance":95},
                {"sourceUrl":"https://a.test/2","score":94.9},
                {"sourceUrl":"https://a.test/3","score":99},
                {"sourceUrl":"javascript:alert(1)","score":100}]},
            {"provider":"FLUFFLE","status":"COMPLETED","sourceUrl":"https://old.test","score":100},
            {"provider":"SAUCENAO","status":"COMPLETED","sourceUrl":"https://e621.net/posts/7","score":90}
        ]);
        let items = cards(
            runs.as_array().unwrap(),
            vec![Favorite {
                site_name: "Favorite".into(),
                source_url: "https://a.test/3".into(),
            }],
        );
        assert_eq!(
            items.iter().map(|c| c.site.as_str()).collect::<Vec<_>>(),
            ["a.test", "e621", "Favorite"]
        );
        assert_eq!(items[0].detail, "score 95");
        assert_eq!(items[2].detail, "Open post");
    }
    #[test]
    fn schedule_switches_to_queue_at_deadline() {
        let value = json!({"state":"scheduled","at":"2026-01-03T02:05:00Z","ahead":3});
        for (now, label) in [
            ("2026-01-01T00:00:00Z", "in 2d 2h"),
            ("2026-01-03T02:04:59Z", "under 1m"),
            ("2026-01-03T02:05:00Z", "queued, 3 ahead"),
        ] {
            assert_eq!(next_scan(&value, now.parse().unwrap()), label);
        }
    }
}

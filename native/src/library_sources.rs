use crate::accounts::Site;
use serde::Deserialize;
use std::collections::BTreeMap;
use url::Url;

const MAX_SHOWN: usize = 3;

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LibrarySources {
    #[serde(default)]
    pub favorite_providers: Vec<String>,
    #[serde(default)]
    pub providers: BTreeMap<String, SourceRun>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceRun {
    pub status: String,
    pub score: Option<f64>,
    pub source_url: Option<String>,
    #[serde(default)]
    pub results: Vec<SourceResult>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceResult {
    pub source_url: Option<String>,
    pub score: Option<f64>,
    pub distance: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceBadge {
    pub key: String,
    pub label: String,
    pub logo_url: Option<String>,
}

fn source_host(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?;
    Some(host.strip_prefix("www.").unwrap_or(host).to_owned())
}

fn canonical_source(host: &str) -> &str {
    match host {
        host if host == "e621.net" || host.ends_with(".e621.net") => "e621",
        "danbooru.donmai.us" => "danbooru",
        "rule34.xxx" | "api.rule34.xxx" => "rule34",
        host => host,
    }
}

pub(crate) fn source_key(raw: &str) -> Option<String> {
    source_host(raw).map(|host| canonical_source(&host).to_owned())
}

fn insert_badge(out: &mut Vec<SourceBadge>, badge: SourceBadge, replace: bool) {
    if let Some(existing) = out.iter_mut().find(|item| item.key == badge.key) {
        if replace {
            *existing = badge;
        }
    } else {
        out.push(badge);
    }
}

/// Sources from all copies, in donor order. The caller supplies already loaded sites and runs.
pub fn badges(files: &[&LibrarySources], sites: &[Site]) -> Vec<SourceBadge> {
    let mut out = Vec::new();
    for file in files {
        for provider in &file.favorite_providers {
            let site = sites
                .iter()
                .find(|site| site.preset_key.as_deref().unwrap_or(&site.id) == provider);
            let badge = match site.and_then(|site| {
                source_key(&site.base_url).map(|key| SourceBadge {
                    key,
                    label: site.name.clone(),
                    logo_url: Some(site.base_url.clone()),
                })
            }) {
                Some(badge) => badge,
                None => SourceBadge {
                    key: format!("provider:{provider}"),
                    label: site.map_or_else(|| "Unknown site".into(), |site| site.name.clone()),
                    logo_url: None,
                },
            };
            insert_badge(&mut out, badge, true);
        }
        for (provider, run) in &file.providers {
            let threshold = match provider.as_str() {
                "SAUCENAO" => 90.,
                "FLUFFLE" => 95.,
                _ => continue,
            };
            if run.status != "COMPLETED" {
                continue;
            }
            let fallback = SourceResult {
                source_url: run.source_url.clone(),
                score: run.score,
                distance: None,
            };
            let results = if run.results.is_empty() {
                std::slice::from_ref(&fallback)
            } else {
                &run.results
            };
            for result in results {
                let score = result
                    .score
                    .or_else(|| (provider == "FLUFFLE").then_some(result.distance).flatten());
                if !score.is_some_and(|score| score >= threshold) {
                    continue;
                }
                let Some(url) = result.source_url.as_deref() else {
                    continue;
                };
                let Some(host) = source_host(url) else {
                    continue;
                };
                insert_badge(
                    &mut out,
                    SourceBadge {
                        key: canonical_source(&host).to_owned(),
                        label: host,
                        logo_url: Some(url.to_owned()),
                    },
                    false,
                );
            }
        }
    }
    if out.is_empty() {
        out.push(SourceBadge {
            key: "local".into(),
            label: "Local copy".into(),
            logo_url: None,
        });
    }
    out
}

/// Return the visible source badges and the number of sources that did not fit.
/// "A", "A and B" or "A, B, and C".
pub(crate) fn site_list(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

/// Where a file's favorites live, as a delete from the viewer needs to say.
#[derive(Debug, PartialEq)]
pub(crate) enum RemoteFavorites {
    /// The file has favorites, but no site settings are loaded to say whether a delete reaches them.
    Unknown,
    /// Names of the sites whose synced favorites a delete also removes; empty when none does.
    Sites(Vec<String>),
}

pub(crate) fn remote_favorites(providers: &[String], sites: &[Site]) -> RemoteFavorites {
    if providers.is_empty() {
        return RemoteFavorites::Sites(Vec::new());
    }
    if sites.is_empty() {
        return RemoteFavorites::Unknown;
    }
    RemoteFavorites::Sites(
        sites
            .iter()
            .filter(|site| {
                site.site_reverse_sync_enabled
                    && providers
                        .iter()
                        .any(|provider| provider == site.preset_key.as_deref().unwrap_or(&site.id))
            })
            .map(|site| site.name.clone())
            .collect(),
    )
}

pub fn visible_badges(badges: &[SourceBadge]) -> (Vec<SourceBadge>, usize) {
    (
        badges.iter().take(MAX_SHOWN).cloned().collect(),
        badges.len().saturating_sub(MAX_SHOWN),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn site(id: &str, name: &str, base_url: &str) -> Site {
        serde_json::from_value(json!({
            "id": id, "name": name, "baseUrl": base_url, "engine": "e621",
            "hasApiKey": false, "hasSessionCookie": false, "isPreset": false, "enabled": true,
            "siteAutoSyncMidnight": false, "siteReverseSyncEnabled": false,
            "siteAutoFavEnabled": false, "sortOrder": 0, "createdAt": "", "updatedAt": "",
            "engineCredentialSchema": "", "engineSupportsSessionCookie": false,
            "access": {"read": {"state": "available"}}
        }))
        .unwrap()
    }

    #[test]
    fn sources_merge_favorites_and_qualified_results_in_donor_order() {
        let file: LibrarySources = serde_json::from_value(json!({
            "favoriteProviders": ["danbooru-id"],
            "providers": {"SAUCENAO": {
                "status": "COMPLETED", "score": 96,
                "results": [
                    {"sourceUrl":"https://danbooru.donmai.us/posts/12","score":96},
                    {"sourceUrl":"https://static2.e621.net/posts/34","score":94},
                    {"sourceUrl":"https://bsky.app/post/1","score":93},
                    {"sourceUrl":"https://low.example/post/4","score":50}
                ]
            }}
        }))
        .unwrap();
        let badges = badges(
            &[&file],
            &[site(
                "danbooru-id",
                "Danbooru",
                "https://danbooru.donmai.us",
            )],
        );
        assert_eq!(
            badges.iter().map(|b| b.label.as_str()).collect::<Vec<_>>(),
            ["Danbooru", "static2.e621.net", "bsky.app"]
        );
        assert_eq!(
            badges.iter().map(|b| b.key.as_str()).collect::<Vec<_>>(),
            ["danbooru", "e621", "bsky.app"]
        );
    }

    #[test]
    fn rule34_alias_and_missing_site_do_not_claim_local_copy() {
        let file: LibrarySources = serde_json::from_value(json!({
            "favoriteProviders": ["rule34-api", "removed"],
            "providers": {"SAUCENAO": {"status":"COMPLETED", "score":90,
                "sourceUrl":"https://rule34.xxx/index.php?id=123"}}
        }))
        .unwrap();
        let result = badges(
            &[&file],
            &[site("rule34-api", "Rule34", "https://api.rule34.xxx")],
        );
        assert_eq!(
            result.iter().map(|b| b.key.as_str()).collect::<Vec<_>>(),
            ["rule34", "provider:removed"]
        );
        assert_eq!(result[0].label, "Rule34");
        assert_eq!(result[1].label, "Unknown site");
        assert!(result[1].logo_url.is_none());
    }

    #[test]
    fn thresholds_status_and_fluffle_distance_control_visibility() {
        let file: LibrarySources = serde_json::from_value(json!({
            "providers": {
                "FLUFFLE": {"status":"COMPLETED","results":[
                    {"sourceUrl":"https://a.example/1","distance":95},
                    {"sourceUrl":"https://b.example/2","score":94.99,"distance":99},
                    {"sourceUrl":"file:///bad","score":100}
                ]},
                "SAUCENAO": {"status":"FAILED","score":100,"sourceUrl":"https://c.example"}
            }
        }))
        .unwrap();
        let result = badges(&[&file], &[]);
        assert_eq!(result.len(), 1);
        assert_eq!(result[0].key, "a.example");
        let local = badges(&[&LibrarySources::default()], &[]);
        assert_eq!(local[0].key, "local");
        assert_eq!(local[0].label, "Local copy");
    }

    #[test]
    fn combines_copies_and_counts_sources_that_do_not_fit() {
        let files: Vec<LibrarySources> = ["one", "two", "three", "four", "five"]
            .iter()
            .map(|name| serde_json::from_value(json!({"favoriteProviders":[name]})).unwrap())
            .collect();
        let refs: Vec<_> = files.iter().collect();
        let all = badges(&refs, &[]);
        let (shown, hidden) = visible_badges(&all);
        assert_eq!(hidden, 2);
        assert_eq!(
            shown.iter().map(|b| b.key.as_str()).collect::<Vec<_>>(),
            ["provider:one", "provider:two", "provider:three"]
        );
        let (shown, hidden) = visible_badges(&all[..2]);
        assert_eq!(shown.len(), 2);
        assert_eq!(hidden, 0);
    }
}

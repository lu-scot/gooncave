use crate::ExploreSite;
use reqwest::Url;

fn host(url: &Url) -> Option<&str> {
    let host = url.host_str()?;
    Some(
        host.strip_prefix("www.")
            .or_else(|| host.strip_prefix("api."))
            .unwrap_or(host),
    )
}

fn remote_id<'a>(engine: &str, url: &'a Url) -> Option<&'a str> {
    let path = url.path().strip_suffix('/').unwrap_or(url.path());
    let id = match engine {
        "danbooru" | "e621" => path.strip_prefix("/posts/")?,
        "moebooru" => path.strip_prefix("/post/show/")?,
        "sankaku" => path
            .strip_prefix("/post/show/")
            .or_else(|| path.strip_prefix("/posts/"))?,
        "philomena" => {
            if let Some(id) = path.strip_prefix("/images/") {
                id
            } else {
                let id = path.strip_prefix('/')?;
                if !id.bytes().all(|c| c.is_ascii_digit()) {
                    return None;
                }
                id
            }
        }
        "shimmie" => path.strip_prefix("/post/view/")?,
        "szurubooru" => path.strip_prefix("/post/")?,
        "furaffinity" => path.strip_prefix("/view/")?,
        _ => return None,
    };
    valid_id(id).then_some(id)
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 50
        && id
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-')
}

fn gelbooru_id(url: &Url) -> Option<String> {
    if url.path().strip_suffix('/').unwrap_or(url.path()) != "/index.php" {
        return None;
    }
    let first = |key| {
        url.query_pairs()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.into_owned())
    };
    if first("page").as_deref() != Some("post") || first("s").as_deref() != Some("view") {
        return None;
    }
    first("id").filter(|id| valid_id(id))
}

/// Returns only the configured site ID and post ID. The pasted URL is never used for requests.
pub fn post_link_target(text: &str, sites: &[ExploreSite]) -> Option<(String, String)> {
    let url = Url::parse(text.trim()).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let target_host = host(&url)?;
    for site in sites.iter().filter(|site| site.enabled) {
        let Ok(base) = Url::parse(&site.base_url) else {
            continue;
        };
        if host(&base) != Some(target_host) {
            continue;
        }
        let id = if site.engine == "gelbooru" {
            gelbooru_id(&url)
        } else {
            remote_id(&site.engine, &url).map(str::to_owned)
        };
        if let Some(id) = id {
            return Some((site.id.clone(), id));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(engine: &str, base: &str, enabled: bool) -> ExploreSite {
        serde_json::from_value(serde_json::json!({
            "id": engine, "engine": engine, "baseUrl": base, "enabled": enabled,
            "accountRevision": "", "name": "", "canFavorite": false,
            "canVote": false, "supportsVote": false
        }))
        .unwrap()
    }

    #[test]
    fn matches_each_provider_post_path_and_host_alias() {
        for (engine, base, link, id) in [
            (
                "danbooru",
                "https://danbooru.example",
                "https://danbooru.example/posts/101",
                "101",
            ),
            (
                "e621",
                "https://e621.example",
                "https://www.e621.example/posts/202/",
                "202",
            ),
            (
                "gelbooru",
                "https://api.rule34.xxx",
                "https://rule34.xxx/index.php?page=post&s=view&id=303",
                "303",
            ),
            (
                "moebooru",
                "https://yande.example",
                "https://yande.example/post/show/404",
                "404",
            ),
            (
                "sankaku",
                "https://chan.example",
                "https://chan.example/post/show/505",
                "505",
            ),
            (
                "sankaku",
                "https://chan.example",
                "https://chan.example/posts/abc_505",
                "abc_505",
            ),
            (
                "philomena",
                "https://derpi.example",
                "https://derpi.example/606",
                "606",
            ),
            (
                "philomena",
                "https://derpi.example",
                "https://derpi.example/images/707",
                "707",
            ),
            (
                "shimmie",
                "https://shim.example",
                "https://shim.example/post/view/808",
                "808",
            ),
            (
                "szurubooru",
                "https://booru.example",
                "https://booru.example/post/909",
                "909",
            ),
            (
                "furaffinity",
                "https://fa.example",
                "https://www.fa.example/view/1010/",
                "1010",
            ),
        ] {
            assert_eq!(
                post_link_target(link, &[site(engine, base, true)]),
                Some((engine.into(), id.into())),
                "{link}"
            );
        }
    }

    #[test]
    fn rejects_non_posts_disabled_sites_and_invalid_ids() {
        let sites = [
            site("e621", "https://e621.example", true),
            site("danbooru", "https://disabled.example", false),
            site("shimmie", "not a URL", true),
        ];
        for link in [
            "cat dog",
            "ftp://e621.example/posts/1",
            "https://evil.example/posts/1",
            "https://e621.example.evil.example/posts/1",
            "https://e621.example/posts?tags=cat",
            "https://e621.example/posts/1%202",
            "https://e621.example/posts/1/extra",
            "https://disabled.example/posts/1",
            "https://e621.example/posts/",
            "https://e621.example/posts/123456789012345678901234567890123456789012345678901",
        ] {
            assert_eq!(post_link_target(link, &sites), None, "{link}");
        }
    }

    #[test]
    fn gelbooru_requires_post_view_and_valid_first_id() {
        let sites = [site("gelbooru", "https://booru.example", true)];
        assert_eq!(
            post_link_target(
                "https://booru.example/index.php?page=post&s=view&id=a%5F1",
                &sites
            ),
            Some(("gelbooru".into(), "a_1".into()))
        );
        for query in [
            "page=post&s=list&id=1",
            "page=post&s=view&id=%20",
            "page=post&s=view&id=&id=1",
        ] {
            assert_eq!(
                post_link_target(&format!("https://booru.example/index.php?{query}"), &sites),
                None
            );
        }
    }
}

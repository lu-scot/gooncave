use super::Post;
use url::Url;

#[derive(Default)]
pub(super) struct Stacks {
    groups: Vec<Group>,
    by_post: Vec<Option<usize>>,
}

struct Group {
    members: Vec<usize>,
    active: usize,
}

struct Identity<'a> {
    post: &'a Post,
    key: String,
    url: Option<String>,
    sources: Vec<String>,
}

impl<'a> Identity<'a> {
    fn new(post: &'a Post) -> Self {
        Self {
            post,
            key: format!("{}:{}", post.site_id, post.remote_id),
            url: canonical_url(&post.source_url),
            sources: post
                .source_urls
                .iter()
                .filter_map(|url| canonical_url(url))
                .collect(),
        }
    }

    fn matches(&self, other: &Self) -> bool {
        self.key != other.key
            && (self.post.md5.as_deref().is_some_and(|md5| {
                !md5.is_empty()
                    && other
                        .post
                        .md5
                        .as_deref()
                        .is_some_and(|other| md5.eq_ignore_ascii_case(other))
            }) || self
                .url
                .as_ref()
                .is_some_and(|url| other.sources.contains(url))
                || other
                    .url
                    .as_ref()
                    .is_some_and(|url| self.sources.contains(url))
                || self.post.same_look_as.contains(&other.key)
                || other.post.same_look_as.contains(&self.key))
    }
}

fn canonical_url(raw: &str) -> Option<String> {
    let url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let raw_host = url.host_str()?;
    let host = raw_host
        .strip_prefix("www.")
        .or_else(|| raw_host.strip_prefix("sfw."))
        .unwrap_or(raw_host);
    let path = url.path().trim_end_matches('/');
    if host == "furaffinity.net" {
        if let Some((kind, id)) = path.strip_prefix('/').and_then(|path| path.split_once('/')) {
            if (kind.eq_ignore_ascii_case("view") || kind.eq_ignore_ascii_case("full"))
                && !id.is_empty()
                && id.bytes().all(|c| c.is_ascii_digit())
            {
                return Some(format!("{host}/view/{id}"));
            }
        }
    }
    let query = url.query().filter(|query| !query.is_empty());
    Some(match query {
        Some(query) => format!("{host}{path}?{query}"),
        None => format!("{host}{path}"),
    })
}

impl Stacks {
    pub(super) fn append(&mut self, posts: &[Post], indices: impl IntoIterator<Item = usize>) {
        let identities: Vec<_> = posts.iter().map(Identity::new).collect();
        self.by_post.resize(posts.len(), None);
        for index in indices {
            let group = self.groups.iter().position(|group| {
                group
                    .members
                    .iter()
                    .any(|&old| identities[old].matches(&identities[index]))
            });
            let group = match group {
                Some(group) => {
                    self.groups[group].members.push(index);
                    group
                }
                None => {
                    let group = self.groups.len();
                    self.groups.push(Group {
                        members: vec![index],
                        active: 0,
                    });
                    group
                }
            };
            self.by_post[index] = Some(group);
        }
    }

    pub(super) fn heads(&self) -> impl Iterator<Item = usize> + '_ {
        self.groups.iter().map(|group| group.members[0])
    }

    pub(super) fn members(&self, index: usize) -> Option<&[usize]> {
        self.group(index).map(|group| group.members.as_slice())
    }

    pub(super) fn active(&self, index: usize) -> usize {
        self.group(index)
            .map_or(index, |group| group.members[group.active])
    }

    fn group(&self, index: usize) -> Option<&Group> {
        self.by_post
            .get(index)
            .copied()
            .flatten()
            .map(|group| &self.groups[group])
    }

    pub(super) fn cycle(&mut self, index: usize) {
        if let Some(group) = self.by_post.get(index).copied().flatten() {
            let group = &mut self.groups[group];
            group.active = (group.active + 1) % group.members.len();
        }
    }

    pub(super) fn adjacent(&self, posts: &[Post], index: usize, direction: isize) -> Option<usize> {
        if direction == 0 {
            return None;
        }
        let mut group = self.by_post.get(index).copied().flatten()?;
        loop {
            group = group.checked_add_signed(direction)?;
            let head = self.groups.get(group)?.members[0];
            if posts.get(head)?.site_id != super::local_history::LIBRARY_SITE {
                return Some(head);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn post(id: &str, md5: Option<&str>, source: &str, links: &[&str]) -> Post {
        serde_json::from_value(json!({
            "remoteId": id, "siteId": "site", "siteName": "Site", "engine": "e621",
            "sourceUrl": source, "sourceUrls": links, "md5": md5, "tags": [],
            "read": false, "favorited": false, "favoriteDeclined": false
        }))
        .unwrap()
    }

    #[test]
    fn later_bridge_joins_the_first_group_without_merging_or_moving_tiles() {
        let posts = [
            post("a", Some("abcdef"), "https://site.test/a", &[]),
            post("b", None, "https://site.test/b", &[]),
            post(
                "c",
                Some("ABCDEF"),
                "https://site.test/c",
                &["https://www.site.test/b/#anchor"],
            ),
            post("d", None, "https://site.test/d", &["https://site.test/c"]),
        ];
        let mut stacks = Stacks::default();
        stacks.append(&posts[..2], 0..2);
        stacks.append(&posts[..3], 2..3);
        stacks.cycle(0);
        stacks.append(&posts, 3..4);
        assert!(stacks.heads().eq([0, 1]));
        assert_eq!(stacks.members(0), Some(&[0, 2, 3][..]));
        assert_eq!(stacks.members(1), Some(&[1][..]));
        assert_eq!(stacks.active(0), 2);
        assert_eq!(stacks.adjacent(&posts, 2, 1), Some(1));
        assert_eq!(stacks.adjacent(&posts, 1, -1), Some(0));
        stacks.cycle(0);
        assert_eq!(stacks.active(0), 3);
        stacks.cycle(0);
        assert_eq!(stacks.active(0), 0);
    }

    #[test]
    fn source_canonicalization_and_visual_links_respect_post_identity() {
        let original = post(
            "a",
            None,
            "HTTPS://SFW.FurAffinity.net:91/FULL/42?ignored#anchor",
            &[],
        );
        let mut same_key = original.clone();
        same_key.same_look_as = vec!["site:a".into()];
        let linked = post(
            "b",
            None,
            "https://site.test/b",
            &["http://www.furaffinity.net/view/42"],
        );
        let mut visual = post("c", None, "https://other.invalid/c", &[]);
        visual.same_look_as = vec!["site:b".into()];
        assert!(!Identity::new(&original).matches(&Identity::new(&same_key)));
        assert!(Identity::new(&original).matches(&Identity::new(&linked)));
        assert!(Identity::new(&linked).matches(&Identity::new(&visual)));
        assert_eq!(
            canonical_url("https://www.site.test/a/?term=x#frag").as_deref(),
            Some("site.test/a?term=x")
        );
        assert_eq!(canonical_url("file:///tmp/file.txt"), None);
    }
}

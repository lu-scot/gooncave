use gooncave_core::{db::Database, files, normalize_tag, read_settings};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub max_grid_columns: usize,
    pub fullscreen_actions: bool,
    pub pull_fullscreen: bool,
    pub double_tap: crate::viewer::DoubleTap,
    pub explore_stack_duplicates: bool,
    pub keep_best_quality: bool,
    pub delete_added_photos: bool,
    pub debug_info: bool,
    pub cache_limit_gb: u64,
    pub video_skip_seconds: u32,
    pub stars_enabled: bool,
    pub auto_vote_on_favorite: bool,
    pub read_tracking_enabled: bool,
    #[serde(skip)]
    pub(crate) blacklist: Blacklist,
    #[serde(skip)]
    pub order: Order,
    #[serde(skip)]
    pub statistics: Option<bool>,
    #[serde(skip)]
    pub has_sites: bool,
    #[serde(skip)]
    pub keep_all: bool,
    #[serde(skip)]
    pub(crate) trash_enabled: bool,
}

#[derive(Clone, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Blacklist {
    pub tags: Vec<String>,
    pub apply_to_gallery: bool,
    pub apply_to_explore: bool,
    pub apply_to_subscriptions: bool,
}

impl Blacklist {
    pub async fn set(db: &Database, tag: String, add: bool) -> Result<Self, String> {
        let tag = normalize_tag(&tag);
        let saved = db
            .call(move |c| {
                let mut list: Self = serde_json::from_value(read_settings(c, "blacklist")?)
                    .map_err(|e| gooncave_core::Error::Storage(e.to_string()))?;
                if add {
                    if !list.tags.contains(&tag) {
                        list.tags.push(tag);
                    }
                } else {
                    list.tags.retain(|t| t != &tag);
                }
                gooncave_core::update_settings(
                    c,
                    "blacklist",
                    serde_json::json!({"tags":list.tags}),
                )
            })
            .await
            .map_err(|e| e.to_string())?;
        serde_json::from_value(saved).map_err(|e| e.to_string())
    }
    pub fn gallery(&self) -> &[String] {
        if self.apply_to_gallery {
            &self.tags
        } else {
            &[]
        }
    }
}

impl Preferences {
    pub async fn load(db: &Database) -> Result<Self, String> {
        let (extra, blacklist, order, statistics, has_sites, keep_all) = db
            .call(|conn| {
                Ok((
                    read_settings(conn, "extra")?,
                    read_settings(conn, "blacklist")?,
                    files::gallery_order(conn)?,
                    gooncave_core::statistics_choice(conn)?,
                    conn.query_row(
                        "SELECT EXISTS(SELECT 1 FROM user_booru_sites WHERE user_id=?1)",
                        [gooncave_core::db::OWNER_ID],
                        |row| row.get::<_, bool>(0),
                    )?,
                    gooncave_core::keeps_every_file(conn)?,
                ))
            })
            .await
            .map_err(|e| e.to_string())?;
        let mut settings: Self = serde_json::from_value(extra).map_err(|e| e.to_string())?;
        let blacklist: Blacklist = serde_json::from_value(blacklist).map_err(|e| e.to_string())?;
        settings.blacklist = blacklist;
        settings.statistics = statistics;
        settings.has_sites = has_sites;
        settings.keep_all = keep_all;
        settings.trash_enabled = gooncave_core::trash_enabled(db)
            .await
            .map_err(|e| e.to_string())?;
        settings.order = match order.as_str() {
            "mtime_desc" => Order::Newest,
            "mtime_asc" => Order::Oldest,
            "random" => Order::random(),
            "rated" if settings.stars_enabled => Order::Stars,
            "rated" => Order::Newest,
            _ => return Err("Invalid Library order. Reset the saved order.".into()),
        };
        Ok(settings)
    }
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Order {
    #[default]
    Newest,
    Oldest,
    Random(u64),
    Stars,
}

impl Order {
    pub fn random() -> Self {
        Self::Random(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64,
        )
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Newest => "mtime_desc",
            Self::Oldest => "mtime_asc",
            Self::Stars => "rated",
            Self::Random(_) => "random",
        }
    }
    /// Position in the Order by row, which lists the options in the web gallery's order.
    pub fn index(self) -> usize {
        match self {
            Self::Stars => 0,
            Self::Newest => 1,
            Self::Oldest => 2,
            Self::Random(_) => 3,
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Query {
    pub tags: String,
    pub photos: bool,
    pub videos: bool,
    pub downloaded: bool,
    pub order: Order,
}

impl Default for Query {
    fn default() -> Self {
        Self {
            tags: String::new(),
            photos: true,
            videos: true,
            downloaded: false,
            order: Order::Newest,
        }
    }
}

/// Adds a required tag, replacing each existing occurrence regardless of its operator.
pub(crate) fn append_tag_term(input: &str, tag: &str) -> String {
    input
        .split_whitespace()
        .filter(|term| term.strip_prefix(['~', '-']).unwrap_or(term) != tag)
        .chain(std::iter::once(tag))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(crate) fn effective_blacklist<'a>(
    blocked: &'a [String],
    search: &str,
) -> impl Iterator<Item = &'a String> {
    let explicit: HashSet<_> = search
        .split(crate::completion::separator)
        .filter(|term| !term.is_empty())
        .map(|term| normalize_tag(term.strip_prefix(['~', '-']).unwrap_or(term)))
        .collect();
    blocked.iter().filter(move |tag| !explicit.contains(*tag))
}

impl Query {
    pub(crate) fn downloaded_only(&self, offline: bool) -> bool {
        self.downloaded || offline
    }

    pub(crate) fn append_tag(&mut self, tag: &str) {
        let name = normalize_tag(tag);
        self.tags = self
            .terms()
            .filter(|term| normalize_tag(term.strip_prefix(['~', '-']).unwrap_or(term)) != name)
            .chain(std::iter::once(tag))
            .collect::<Vec<_>>()
            .join(" ");
    }
    pub(crate) fn terms(&self) -> impl Iterator<Item = &str> {
        let mut seen = HashSet::new();
        self.tags
            .split(crate::completion::separator)
            .filter(move |term| !term.is_empty() && seen.insert(*term))
    }

    pub fn filters(&self, offline: bool) -> Option<HashMap<String, String>> {
        let mut args = HashMap::new();
        match (self.photos, self.videos) {
            (false, false) => return None,
            (true, true) => {}
            (photos, _) => {
                args.insert(
                    "mediaType".into(),
                    if photos { "IMAGE" } else { "VIDEO" }.into(),
                );
            }
        }
        if self.downloaded_only(offline) {
            args.insert("location".into(), "LOCAL".into());
        }
        if let Order::Random(seed) = self.order {
            args.insert("seed".into(), seed.to_string());
        }
        args.insert("sort".into(), self.order.key().into());
        let tags = self.tags.trim();
        if !tags.is_empty() {
            args.insert("tags".into(), tags.to_owned());
        }
        Some(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn library_sync_requires_a_configured_site_even_if_no_credentials_are_saved() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        assert!(!Preferences::load(&db).await.unwrap().has_sites);
        db.call(|conn| {
            conn.execute("INSERT INTO user_booru_sites (id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at)
                VALUES ('11111111-2222-3333-4444-555555555555',?1,'Test','e621','https://example.invalid',0,1,0,'now','now')",
                [gooncave_core::db::OWNER_ID])?;
            Ok(())
        }).await.unwrap();
        assert!(Preferences::load(&db).await.unwrap().has_sites);
    }

    #[tokio::test]
    async fn remembers_order_but_not_search_or_seed() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        assert_eq!(Preferences::load(&db).await.unwrap().order, Order::Newest);
        db.call(|conn| files::save_gallery_order(conn, Order::Oldest.key()))
            .await
            .unwrap();
        assert_eq!(Preferences::load(&db).await.unwrap().order, Order::Oldest);
        assert!(db
            .call(|conn| files::save_gallery_order(conn, "other"))
            .await
            .is_err());
        assert_eq!(Preferences::load(&db).await.unwrap().order, Order::Oldest);
        db.call(|conn| files::save_gallery_order(conn, Order::Random(17).key()))
            .await
            .unwrap();
        assert!(
            matches!(Preferences::load(&db).await.unwrap().order,Order::Random(seed) if seed!=17)
        );
    }

    #[test]
    fn appending_a_tag_replaces_its_operators_and_keeps_other_terms() {
        assert_eq!(append_tag_term(" \t", "wolf"), "wolf");
        assert_eq!(
            append_tag_term("  -wolf\tcanine ~fox wolf ~wolf  score:>5 ", "wolf"),
            "canine ~fox score:>5 wolf"
        );
        assert_eq!(
            append_tag_term("canine,fox -fur", "wolf"),
            "canine,fox -fur wolf"
        );
        assert_eq!(append_tag_term("wolf", "wolf"), "wolf");
        let mut query = Query {
            tags: "-Wolf,cat ~WOLF".into(),
            ..Default::default()
        };
        query.append_tag("wolf");
        assert_eq!(query.tags, "cat wolf");
    }

    #[test]
    fn applies_blacklist_except_explicit_terms() {
        let q = Query {
            tags: "  ~Cat,dog -fish  ".into(),
            ..Default::default()
        };
        let blocked = ["cat".into(), "dog".into(), "fish".into(), "bird".into()];
        let excludes: Vec<_> = effective_blacklist(&blocked, &q.tags).collect();
        assert_eq!(excludes, [String::from("bird")].iter().collect::<Vec<_>>());
        let filters = q.filters(false).unwrap();
        assert_eq!(filters["tags"], "~Cat,dog -fish");
        assert_eq!(filters["sort"], "mtime_desc");
        assert!(!filters.contains_key("mediaType"));
    }

    #[test]
    fn offline_limits_library_results_to_local_files_without_changing_user_filters() {
        let q = Query::default();
        assert!(!q.filters(false).unwrap().contains_key("location"));
        assert_eq!(q.filters(true).unwrap()["location"], "LOCAL");
        assert!(!q.filters(false).unwrap().contains_key("location"));
    }

    #[test]
    fn preserves_seed_and_does_not_query_when_both_types_are_off() {
        let mut q = Query {
            photos: false,
            downloaded: true,
            order: Order::Random(17),
            ..Default::default()
        };
        let f = q.filters(false).unwrap();
        assert_eq!(f["mediaType"], "VIDEO");
        assert_eq!(f["location"], "LOCAL");
        assert_eq!(f["seed"], "17");
        assert_eq!(f, q.filters(false).unwrap());
        q.videos = false;
        assert!(q.filters(false).is_none());
        q.photos = true;
        q.order = Order::Oldest;
        let f = q.filters(false).unwrap();
        assert_eq!(f["mediaType"], "IMAGE");
        assert_eq!(f["sort"], "mtime_asc");
        assert!(!f.contains_key("seed"));
    }
}

#[test]
fn selecting_a_tag_replaces_operators_and_preserves_filters() {
    let mut q = Query {
        tags: "sun -forest ~forest forest sunset".into(),
        videos: false,
        ..Default::default()
    };
    q.append_tag("forest");
    assert_eq!(q.tags, "sun sunset forest");
    assert!(!q.videos);
}

#[tokio::test]
async fn blacklist_edits_preserve_settings_and_apply_only_when_enabled() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    let list = Blacklist::set(&db, "Blue Fox".into(), true).await.unwrap();
    assert_eq!(list.tags, ["blue_fox"]);
    assert!(list.gallery().is_empty());
    db.call(|c| {
        gooncave_core::update_settings(c, "blacklist", serde_json::json!({"applyToGallery":true}))
    })
    .await
    .unwrap();
    let list = Blacklist::set(&db, "blue_fox".into(), true).await.unwrap();
    assert_eq!(list.gallery(), ["blue_fox"]);
    assert!(Blacklist::set(&db, "blue_fox".into(), false)
        .await
        .unwrap()
        .gallery()
        .is_empty());
    assert!(Preferences::load(&db)
        .await
        .unwrap()
        .blacklist
        .tags
        .is_empty());
}

use gooncave_core::{db::Database, files};
use serde::Deserialize;
use std::collections::HashMap;

pub(crate) const PAGE_SIZE: usize = 200;

#[derive(Clone, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct File {
    pub id: String,
    pub sha256: String,
    pub days_left: Option<i64>,
    pub path: String,
    pub thumb_path: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: Option<i64>,
    pub created_at: Option<String>,
    pub duration_ms: Option<i64>,
    pub media_type: Option<String>,
    pub location_type: Option<String>,
    pub stars: Option<i64>,
    pub next_star_at: Option<String>,
    #[serde(default)]
    pub has_relations: bool,
    #[serde(default)]
    pub provider_gif: bool,
    #[serde(default)]
    pub preview_problem: Option<String>,
    #[serde(default)]
    pub unreadable: bool,
    #[serde(flatten)]
    pub sources: crate::library_sources::LibrarySources,
}

impl File {
    /// The words a tile without a thumbnail shows. Mirrors `noPreviewReason` and the
    /// media-type fallback in `frontend/src/features/library/noPreview.ts` and `GalleryCard.tsx`.
    pub fn no_preview_reason(&self) -> String {
        if let Some(problem) = &self.preview_problem {
            return problem.clone();
        }
        let media = self.media_type.as_deref().unwrap_or_default();
        if media != "VIDEO" {
            return media.to_lowercase();
        }
        if !self.sources.favorite_providers.is_empty() {
            return "No preview yet. GoonCave is downloading one from the site.".into();
        }
        if self.location_type.as_deref() == Some("REMOTE") {
            return "No preview yet. The video is not on this device. Open it to download it."
                .into();
        }
        if self.unreadable {
            let extension = self
                .path
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .to_lowercase();
            return format!(
                "iPhone cannot make a preview of .{extension} videos. Open the video to watch it."
            );
        }
        "No preview yet. Open the video to watch it.".into()
    }
}

#[derive(Deserialize, Debug)]
pub struct Page {
    pub files: Vec<File>,
    pub total: usize,
}

#[cfg(test)]
pub async fn page(
    db: &Database,
    filters: HashMap<String, String>,
    offset: usize,
) -> Result<Page, String> {
    page_with_blacklist(db, filters, offset, Vec::new()).await
}

pub async fn page_with_blacklist(
    db: &Database,
    mut filters: HashMap<String, String>,
    offset: usize,
    blocked: Vec<String>,
) -> Result<Page, String> {
    filters.insert("limit".into(), PAGE_SIZE.to_string());
    filters.insert("offset".into(), offset.to_string());
    let data = files::list_files_with_blacklist(db, filters, blocked)
        .await
        .map_err(|e| e.to_string())?;
    serde_json::from_value(data).map_err(|e| format!("Cannot read the library page: {e}"))
}

#[derive(Default, PartialEq)]
pub(crate) enum PageMode {
    #[default]
    Append,
    Scan,
    Imported,
}

impl PageMode {
    pub fn apply(self, files: &mut Vec<File>, page: Vec<File>) -> bool {
        match self {
            Self::Imported => *files = page,
            Self::Append => files.extend(page),
            Self::Scan => return merge_preview(files, page),
        }
        false
    }
}

/// Update existing tiles in place and append newly discovered files.
/// Return whether applying the requested order needs a user refresh.
fn merge_preview(files: &mut Vec<File>, page: Vec<File>) -> bool {
    let order_changed = !page
        .iter()
        .take(files.len())
        .map(|file| &file.id)
        .eq(files.iter().map(|file| &file.id));
    let positions: HashMap<_, _> = files
        .iter()
        .enumerate()
        .map(|(index, file)| (file.id.clone(), index))
        .collect();
    for file in page {
        if let Some(&index) = positions.get(&file.id) {
            files[index] = file;
        } else if files.len() < PAGE_SIZE {
            files.push(file);
        }
    }
    order_changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_without_a_thumbnail_say_why_or_name_the_media_type() {
        let file = |json: serde_json::Value| -> File { serde_json::from_value(json).unwrap() };
        let base = |media: &str, location: &str| {
            serde_json::json!({
                "id": "a", "sha256": "a", "path": "clip.MKV",
                "mediaType": media, "locationType": location
            })
        };
        assert_eq!(file(base("IMAGE", "LOCAL")).no_preview_reason(), "image");
        assert_eq!(
            file(base("VIDEO", "LOCAL")).no_preview_reason(),
            "No preview yet. Open the video to watch it."
        );
        assert_eq!(
            file(base("VIDEO", "REMOTE")).no_preview_reason(),
            "No preview yet. The video is not on this device. Open it to download it."
        );
        let mut downloading = base("VIDEO", "REMOTE");
        downloading["favoriteProviders"] = serde_json::json!(["e621"]);
        assert_eq!(
            file(downloading).no_preview_reason(),
            "No preview yet. GoonCave is downloading one from the site."
        );
        let mut refused = base("VIDEO", "LOCAL");
        refused["unreadable"] = true.into();
        assert_eq!(
            file(refused).no_preview_reason(),
            "iPhone cannot make a preview of .mkv videos. Open the video to watch it."
        );
        let mut problem = base("VIDEO", "REMOTE");
        problem["previewProblem"] = "The site refused the picture.".into();
        assert_eq!(
            file(problem).no_preview_reason(),
            "The site refused the picture."
        );
    }

    #[tokio::test]
    async fn library_page_preserves_saved_source_badge_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        db.call(|c| {
            c.execute("INSERT INTO folders (id,user_id,path,type,status,created_at,updated_at)
                VALUES ('folder','device-owner','/fixture','LOCAL','ACTIVE','now','now')", [])?;
            c.execute("INSERT INTO active_library_folders (id) VALUES ('folder')", [])?;
            c.execute("INSERT INTO files
                (id,folder_id,path,size_bytes,mtime,sha256,media_type,location_type,created_at,updated_at)
                VALUES ('file','folder','/fixture/a.jpg',10,'now','hash','IMAGE','LOCAL','now','now')", [])?;
            c.execute("INSERT INTO favorite_items
                (user_id,provider,remote_id,file_path,created_at,updated_at)
                VALUES ('device-owner','e621','1','/fixture/a.jpg','now','now')", [])?;
            c.execute("INSERT INTO provider_runs
                (id,file_id,provider,status,cached_hit,score,source_url,created_at)
                VALUES ('run','file','SAUCENAO','COMPLETED',0,95,'https://e621.net/posts/1','now')", [])?;
            Ok(())
        }).await.unwrap();
        let raw = files::list_files_with_blacklist(&db, HashMap::new(), vec![])
            .await
            .unwrap();
        assert_eq!(raw["files"][0]["favoriteProviders"][0], "e621");
        assert_eq!(raw["files"][0]["providers"]["SAUCENAO"]["score"], 95.0);
        let page: Page = serde_json::from_value(raw).unwrap();
        let sources = &page.files[0].sources;
        assert_eq!(sources.favorite_providers, ["e621"]);
        assert_eq!(sources.providers["SAUCENAO"].score, Some(95.));
        assert_eq!(
            sources.providers["SAUCENAO"].source_url.as_deref(),
            Some("https://e621.net/posts/1")
        );
    }

    #[test]
    fn scans_preserve_positions_but_explicit_imports_replace_the_page() {
        let tile = |id: &str| File {
            id: id.into(),
            sha256: id.into(),
            days_left: None,
            path: id.into(),
            width: None,
            height: None,
            size_bytes: None,
            created_at: None,
            duration_ms: None,
            media_type: None,
            location_type: None,
            stars: None,
            next_star_at: None,
            has_relations: false,
            provider_gif: false,
            preview_problem: None,
            unreadable: false,
            sources: Default::default(),
            thumb_path: None,
        };
        let mut files = vec![tile("b")];
        let mut repaired = tile("b");
        repaired.thumb_path = Some("/fixture/b.jpg".into());
        assert!(!PageMode::Scan.apply(&mut files, vec![repaired.clone(), tile("c")]));
        assert_eq!(files, vec![repaired.clone(), tile("c")]);
        assert!(PageMode::Scan.apply(&mut files, vec![tile("a"), repaired.clone(), tile("c")]));
        assert_eq!(files, vec![repaired, tile("c"), tile("a")]);
        assert!(PageMode::Scan.apply(&mut files, vec![]));
        assert_eq!(files.len(), 3);
        assert!(!PageMode::Imported.apply(&mut files, vec![tile("d"), tile("a")]));
        assert_eq!(files, vec![tile("d"), tile("a")]);
        assert!(!PageMode::Append.apply(&mut files, vec![tile("e")]));
        assert_eq!(files, vec![tile("d"), tile("a"), tile("e")]);
        assert!(!PageMode::Imported.apply(&mut files, vec![]));
        assert!(files.is_empty());
    }

    #[tokio::test]
    async fn uses_core_filters_without_starting_a_server() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        let empty = page(&db, HashMap::new(), 0).await.unwrap();
        assert_eq!(empty.total, 0);
        assert!(empty.files.is_empty());
        let invalid = HashMap::from([("mediaType".into(), "UNKNOWN".into())]);
        assert!(page(&db, invalid, 0)
            .await
            .unwrap_err()
            .contains("mediaType"));
    }
}

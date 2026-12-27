use gooncave_core::{db::Database, files};
use serde::Deserialize;
use std::collections::HashMap;

pub(crate) const PAGE_SIZE: usize = 200;

#[derive(Deserialize, Debug, PartialEq)]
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
    pub stars: Option<i64>,
    pub next_star_at: Option<String>,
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

/// Keep tile indices stable while a scan publishes files in a different
/// order. Return whether applying the requested order needs a user refresh.
fn merge_preview(files: &mut Vec<File>, page: Vec<File>) -> bool {
    let existing: std::collections::HashSet<_> = files.iter().map(|f| f.id.as_str()).collect();
    let changed = !page.starts_with(files);
    let extra: Vec<_> = page
        .into_iter()
        .filter(|f| !existing.contains(f.id.as_str()))
        .take(PAGE_SIZE.saturating_sub(files.len()))
        .collect();
    files.extend(extra);
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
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
            stars: None,
            next_star_at: None,
            thumb_path: None,
        };
        let mut files = vec![tile("b")];
        assert!(!PageMode::Scan.apply(&mut files, vec![tile("b"), tile("c")]));
        assert!(PageMode::Scan.apply(&mut files, vec![tile("a"), tile("b"), tile("c")]));
        assert_eq!(files, vec![tile("b"), tile("c"), tile("a")]);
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

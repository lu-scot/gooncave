use gooncave_core::db::Database;
use serde_json::Value;
use std::path::Path;
use std::sync::Mutex;

#[cfg(target_os = "ios")]
pub(crate) async fn import(db: &Database) -> Result<Option<Value>, String> {
    let Some(inbox) = crate::ios_inbox::inbox() else {
        return Ok(None);
    };
    import_at(db, &inbox).await
}

pub(crate) async fn import_at(db: &Database, inbox: &Path) -> Result<Option<Value>, String> {
    let result = Mutex::new(None);
    crate::ios_inbox::import_shared(db, inbox, |message| {
        if message["state"] != "adding" {
            *result.lock().unwrap_or_else(|p| p.into_inner()) = Some(message);
        }
    })
    .await;
    match result.into_inner().unwrap_or_else(|p| p.into_inner()) {
        None => Ok(None),
        Some(message) if message["state"] == "done" => Ok(Some(message["result"].clone())),
        Some(message) => Err(message["error"]
            .as_str()
            .unwrap_or("Cannot add shared files")
            .to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_completed_batches_are_imported_and_removed() {
        let temporary = tempfile::tempdir().unwrap();
        let db = Database::open(
            &temporary.path().join("data"),
            &temporary.path().join("library"),
        )
        .unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let inbox = temporary.path().join("Inbox");
        let complete = inbox.join("done/0");
        let staging = inbox.join(".writing/0");
        std::fs::create_dir_all(&complete).unwrap();
        std::fs::create_dir_all(&staging).unwrap();
        ::image::RgbImage::new(32, 32)
            .save(complete.join("photo.png"))
            .unwrap();
        ::image::RgbImage::new(32, 32)
            .save(staging.join("unfinished.png"))
            .unwrap();
        let result = import_at(&db, &inbox).await.unwrap().unwrap();
        assert_eq!(result["uploaded"].as_array().unwrap().len(), 1);
        assert!(!inbox.join("done").exists());
        assert!(staging.join("unfinished.png").exists());
        assert!(db.library().root.join("photo.png").exists());
        assert!(import_at(&db, &inbox).await.unwrap().is_none());
    }
}

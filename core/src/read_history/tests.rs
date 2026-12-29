use super::*;

#[tokio::test]
async fn history_mixes_posts_with_opened_files_but_not_files_only_marked_read() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    db.call(|c| {
            let at = "2026-01-01T00:00:0";
            c.execute_batch(&format!("
                INSERT INTO folders (id, user_id, path, type, status, created_at, updated_at)
                  VALUES ('d', '{OWNER_ID}', '/library', 'LOCAL', 'ACTIVE', '{at}0Z', '{at}0Z');
                INSERT INTO active_library_folders (id) VALUES ('d');
                INSERT INTO files (id, folder_id, path, size_bytes, mtime, sha256, media_type, location_type, created_at, updated_at) VALUES
                  ('here', 'd', '/library/a.png', 1, '{at}0Z', 'a', 'IMAGE', 'LOCAL', '{at}0Z', '{at}0Z'),
                  ('away', 'd', '/library/b.png', 1, '{at}0Z', 'b', 'IMAGE', 'REMOTE', '{at}0Z', '{at}0Z'),
                  ('scrolled', 'd', '/library/c.png', 1, '{at}0Z', 'c', 'IMAGE', 'LOCAL', '{at}0Z', '{at}0Z'),
                  ('binned', 'd', '/library/d.png', 1, '{at}0Z', 'd', 'IMAGE', 'LOCAL', '{at}0Z', '{at}0Z');
                INSERT INTO trash (sha256, trashed_at) VALUES ('d', '{at}0Z');
                INSERT INTO read_marks (scope, item_key, user_id, read_at) VALUES
                  ('opened', 'here', '{OWNER_ID}', '{at}3Z'),
                  ('opened', 'away', '{OWNER_ID}', '{at}2Z'),
                  ('file', 'scrolled', '{OWNER_ID}', '{at}4Z'),
                  ('opened', 'binned', '{OWNER_ID}', '{at}5Z');
            "))?;
            Ok(())
        })
        .await
        .unwrap();

    let page = |query: HashMap<String, String>| history(State(db.clone()), Query(query));
    let Json(first) = page(HashMap::from([("limit".to_owned(), "1".to_owned())]))
        .await
        .unwrap();
    assert_eq!(first["posts"][0]["remoteId"], "here");
    assert_eq!(first["posts"][0]["siteId"], LIBRARY_SITE);
    assert_eq!(first["posts"][0]["libraryLocation"], "LOCAL");

    let cursor = first["nextCursor"].as_str().unwrap().to_owned();
    let Json(second) = page(HashMap::from([("cursor".to_owned(), cursor)]))
        .await
        .unwrap();
    assert_eq!(second["posts"].as_array().unwrap().len(), 1);
    assert_eq!(second["posts"][0]["remoteId"], "away");
    assert_eq!(second["posts"][0]["libraryLocation"], "REMOTE");
}

#[tokio::test]
async fn a_file_deleted_while_history_loads_does_not_fail_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    let gone = HashMap::from([("gone".to_owned(), "2026-01-01T00:00:00Z".to_owned())]);
    assert!(opened_entries(&db, gone).await.unwrap().is_empty());
    let mut shown = HashMap::from([(
        "site:1".to_owned(),
        json!({"remoteId": "1", "libraryFileId": "gone"}),
    )]);
    with_library_copies(&db, &mut shown).await.unwrap();
    assert!(shown["site:1"].get("libraryLocation").is_none());
}

async fn history_db() -> (tempfile::TempDir, Database) {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    let site = "fixture";
    db.call(move |c| {
            let at = "2026-01-0";
            c.execute_batch(&format!("
                INSERT INTO user_booru_sites (id, user_id, name, engine, base_url, is_preset, enabled, sort_order, created_at, updated_at)
                  VALUES ('{site}', '{OWNER_ID}', 'Fixture', 'e621', 'https://e621.net', 0, 1, 0, '{at}1T00:00:00Z', '{at}1T00:00:00Z');
                INSERT INTO folders (id, user_id, path, type, status, created_at, updated_at)
                  VALUES ('d', '{OWNER_ID}', '/library', 'LOCAL', 'ACTIVE', '{at}1T00:00:00Z', '{at}1T00:00:00Z');
                INSERT INTO active_library_folders (id) VALUES ('d');
                INSERT INTO files (id, folder_id, path, size_bytes, mtime, sha256, media_type, location_type, created_at, updated_at) VALUES
                  ('fox-file', 'd', '/library/a.png', 1, '{at}1T00:00:00Z', 'a', 'IMAGE', 'LOCAL', '{at}1T00:00:00Z', '{at}1T00:00:00Z');
                INSERT INTO file_tags (file_id, tag, canonical_tag, category, source, created_at, updated_at)
                  VALUES ('fox-file', 'fox', 'fox', 'general', 'manual', '{at}1T00:00:00Z', '{at}1T00:00:00Z');
                INSERT INTO tag_aliases (antecedent, consequent, source) VALUES ('vulpes', 'fox', 'custom');
                INSERT INTO read_marks (scope, item_key, user_id, read_at, post) VALUES
                  ('post', '{site}:1', '{OWNER_ID}', '{at}1T00:00:00.000Z', '{{\"remoteId\":\"1\",\"tagNames\":[\"Fox\",\"fox\",\"red\"]}}'),
                  ('post', '{site}:2', '{OWNER_ID}', '{at}5T00:00:00.000Z', '{{\"remoteId\":\"2\",\"tagNames\":[\"wolf\"]}}');
                INSERT INTO read_marks (scope, item_key, user_id, read_at) VALUES
                  ('opened', 'fox-file', '{OWNER_ID}', '{at}3T00:00:00.000Z'),
                  ('file', 'fox-file', '{OWNER_ID}', '{at}3T00:00:00.000Z');
            "))?;
            Ok(())
        })
        .await
        .unwrap();
    (dir, db)
}

fn ids(page: &Value) -> Vec<&str> {
    page["posts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|post| post["remoteId"].as_str().unwrap())
        .collect()
}

#[tokio::test]
async fn history_finds_posts_and_gallery_files_by_tag_and_period() {
    let (_dir, db) = history_db().await;
    let page = |pairs: &[(&str, &str)]| {
        history(
            State(db.clone()),
            Query(
                pairs
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            ),
        )
    };
    let Json(all) = page(&[]).await.unwrap();
    assert_eq!(ids(&all), ["2", "fox-file", "1"]);
    let Json(foxes) = page(&[("tags", "fox")]).await.unwrap();
    assert_eq!(ids(&foxes), ["fox-file", "1"]);
    let Json(both) = page(&[("tags", "fox red")]).await.unwrap();
    assert_eq!(ids(&both), ["1"]);
    let Json(alias) = page(&[("tags", "vulpes")]).await.unwrap();
    assert_eq!(ids(&alias), ["fox-file"]);
    let Json(recent) = page(&[("since", "2026-01-03T00:00:00Z")]).await.unwrap();
    assert_eq!(ids(&recent), ["2", "fox-file"]);
    assert!(page(&[("since", "yesterday")]).await.is_err());
    db.call(|c| {
            c.execute(
                "INSERT INTO file_tag_suppressions (file_id, tag, created_at) VALUES ('fox-file', 'fox', '2026-01-09T00:00:00Z')",
                [],
            )?;
            Ok(())
        })
        .await
        .unwrap();
    let Json(removed_by_hand) = page(&[("tags", "fox")]).await.unwrap();
    assert_eq!(ids(&removed_by_hand), ["1"]);
}

#[tokio::test]
async fn removing_entries_makes_them_unread_and_leaves_the_rest() {
    let (_dir, db) = history_db().await;
    let site = "fixture";
    let Json(done) = remove(
        State(db.clone()),
        Ok(Json(
            json!({"entries": [format!("{site}:1"), "library:fox-file"]}),
        )),
    )
    .await
    .unwrap();
    assert_eq!(done["removed"], 3);
    let Json(left) = history(State(db.clone()), Query(HashMap::new()))
        .await
        .unwrap();
    assert_eq!(ids(&left), ["2"]);
    assert!(remove(
        State(db.clone()),
        Ok(Json(json!({"entries": ["no-colon"]})))
    )
    .await
    .is_err());
}

#[test]
fn a_snapshot_keeps_the_tag_names_to_search() {
    let tagged = json!({"remoteId": "7", "tags": [{"tag": "fox", "category": "species"}]});
    let kept: Value =
        serde_json::from_str(&snapshot(b"key", "site", "7", &tagged).unwrap()).unwrap();
    assert_eq!(kept["tagNames"], json!(["fox"]));
    let again: Value = serde_json::from_str(&snapshot(&[], "site", "7", &kept).unwrap()).unwrap();
    assert_eq!(again["tagNames"], json!(["fox"]));
    let crowded = json!({"remoteId": "7", "tagNames": vec!["t".repeat(200); 200]});
    let kept: Value = serde_json::from_str(&snapshot(&[], "site", "7", &crowded).unwrap()).unwrap();
    assert_eq!(kept["remoteId"], "7");
    assert!(kept.get("tagNames").is_none());
}

#[test]
fn a_snapshot_keeps_only_the_post_and_refuses_another_post() {
    let post = json!({
        "remoteId": "7", "previewUrl": "https://cdn.example/7.jpg", "sampleUrl": null,
        "fileUrl": "https://cdn.example/7.png", "width": 10, "height": 20, "score": 3,
        "rating": "s", "md5": "abc", "createdAt": null, "favCount": 1, "uploader": "me",
        "fileExt": "png", "fileSize": 5, "parentId": null, "hasChildren": false, "poolIds": [],
        "siteId": "site", "read": true, "libraryFileId": "file", "tags": [{"tag": "fox"}]
    });
    let kept: Value = serde_json::from_str(&snapshot(b"key", "site", "7", &post).unwrap()).unwrap();
    assert_eq!(kept["previewUrl"], "https://cdn.example/7.jpg");
    assert!(
        kept.get("siteId").is_none() && kept.get("tags").is_none() && kept.get("read").is_none()
    );
    assert_eq!(snapshot(b"key", "site", "8", &post), None);
    assert_eq!(
        snapshot(
            b"key",
            "site",
            "7",
            &json!({"remoteId": "7", "previewUrl": "javascript:x"})
        ),
        None
    );
}

#[test]
fn a_proxied_link_is_kept_as_the_site_address_only_for_its_own_site() {
    let link = explore::signed(b"key", "fa", &json!("https://t.furaffinity.net/1.jpg"));
    let post = json!({"remoteId": "1", "previewUrl": link});
    let kept: Value = serde_json::from_str(&snapshot(b"key", "fa", "1", &post).unwrap()).unwrap();
    assert_eq!(kept["previewUrl"], "https://t.furaffinity.net/1.jpg");
    assert_eq!(snapshot(b"key", "other", "1", &post), None);
    assert_eq!(snapshot(b"other key", "fa", "1", &post), None);
}

#[tokio::test]
async fn native_history_pages_through_reads_and_signs_remote_media() {
    let (_dir, db) = history_db().await;
    let key = explore::media_key(&db).await.unwrap();
    let preview = "https://cdn.example.invalid/7-preview.jpg";
    let original = format!(
        "https://cdn.example.invalid/7.png?token={}",
        "x".repeat(1960)
    );
    let signed_original = explore::signed(&key, "fixture", &json!(original));
    assert!(original.len() < MAX_URL_LENGTH);
    assert!(signed_original.as_str().unwrap().len() > MAX_URL_LENGTH);
    let post: crate::ExplorePost = serde_json::from_value(json!({
        "remoteId":"7", "siteId":"fixture", "siteName":"Fixture", "engine":"e621",
        "sourceUrl":"https://e621.net/posts/7", "previewUrl":explore::signed(&key, "fixture", &json!(preview)),
        "fileUrl":signed_original, "tags":[{"tag":"fox", "category":"general"}],
        "read":false, "favorited":false, "favoriteDeclined":false
    }))
    .unwrap();
    assert_eq!(
        crate::mark_explore_posts_read(&db, &[post.clone(), post])
            .await
            .unwrap(),
        1
    );

    let mut query = ExploreHistoryQuery {
        tags: "FOX, fox".into(),
        limit: 1,
        ..Default::default()
    };
    let first = explore_history(&db, &query).await.unwrap();
    let [entry] = first.entries.as_slice() else {
        panic!("Expected one post on the first page");
    };
    assert_eq!(entry.post.remote_id, "7");
    assert!(entry.post.read);
    assert!(entry.post.tags.is_empty());
    assert_eq!(
        explore::verified_media(&key, entry.post.preview_url.as_deref().unwrap()),
        Some(("fixture".into(), preview.into()))
    );
    assert_eq!(
        explore::verified_media(&key, entry.post.file_url.as_deref().unwrap()),
        Some(("fixture".into(), original))
    );

    assert_eq!(
        crate::mark_explore_posts_read(&db, std::slice::from_ref(&entry.post))
            .await
            .unwrap(),
        1
    );
    let reopened = explore_history(&db, &query).await.unwrap();
    assert_eq!(reopened.entries[0].post.remote_id, "7");

    query.cursor = reopened.next_cursor;
    assert!(query.cursor.is_some());
    let second = explore_history(&db, &query).await.unwrap();
    let [entry] = second.entries.as_slice() else {
        panic!("Expected one file on the second page");
    };
    assert_eq!(entry.post.site_id, LIBRARY_SITE);
    assert_eq!(entry.post.library_file_id.as_deref(), Some("fox-file"));
    assert_eq!(entry.library_location.as_deref(), Some("LOCAL"));
    assert_eq!(entry.post.library_location.as_deref(), Some("LOCAL"));
    assert_eq!(entry.read_at, "2026-01-03T00:00:00.000Z");

    query.cursor = None;
    query.site_ids = Some(Vec::new());
    let files_only = explore_history(&db, &query).await.unwrap();
    assert_eq!(files_only.entries.len(), 1);
    assert_eq!(files_only.entries[0].post.site_id, LIBRARY_SITE);
    assert!(files_only.next_cursor.is_none());
}

#[tokio::test]
async fn native_history_mixed_removal_keeps_the_library_file() {
    let (_dir, db) = history_db().await;
    let keys = ["library:fox-file".into(), "fixture:2".into()];
    assert_eq!(remove_explore_history(&db, &keys).await.unwrap(), 3);
    assert_eq!(remove_explore_history(&db, &keys).await.unwrap(), 0);

    let page = explore_history(&db, &ExploreHistoryQuery::default())
        .await
        .unwrap();
    let [entry] = page.entries.as_slice() else {
        panic!("Expected the unselected post");
    };
    assert_eq!(entry.post.remote_id, "1");

    assert_eq!(
        db.call(|conn| {
            Ok(conn.query_row(
                "SELECT count(*) FROM files WHERE id = 'fox-file'",
                [],
                |row| row.get::<_, i64>(0),
            )?)
        })
        .await
        .unwrap(),
        1
    );
}

#[tokio::test]
async fn native_history_disable_erases_history_and_unread_removal_is_scoped() {
    let (_dir, db) = history_db().await;
    assert_eq!(
        remove_explore_history(&db, &["fixture:2".into()])
            .await
            .unwrap(),
        1
    );
    assert!(remove_explore_history(&db, &["no-colon".into()])
        .await
        .is_err());
    let query = ExploreHistoryQuery::default();
    let page = explore_history(&db, &query).await.unwrap();
    assert_eq!(page.entries.len(), 2);

    let entry = page
        .entries
        .into_iter()
        .find(|e| e.post.site_id == "fixture")
        .unwrap();
    set_explore_history_enabled(&db, false).await.unwrap();
    assert_eq!(
        crate::mark_explore_posts_read(&db, std::slice::from_ref(&entry.post))
            .await
            .unwrap(),
        0
    );
    crate::mark_library_opened(&db, "fox-file").await.unwrap();
    assert!(explore_history(&db, &query)
        .await
        .unwrap()
        .entries
        .is_empty());
    db.call(|c| {
        let mut query = c.prepare("SELECT DISTINCT scope FROM read_marks")?;
        let scopes = query
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        assert_eq!(scopes, ["file"]);
        assert_eq!(
            crate::settings::read(c, "extra")?["readTrackingEnabled"],
            false
        );
        Ok(())
    })
    .await
    .unwrap();

    set_explore_history_enabled(&db, true).await.unwrap();
    assert_eq!(
        crate::mark_explore_posts_read(&db, &[entry.post])
            .await
            .unwrap(),
        1
    );
    crate::mark_library_opened(&db, "fox-file").await.unwrap();
    assert_eq!(explore_history(&db, &query).await.unwrap().entries.len(), 2);
}

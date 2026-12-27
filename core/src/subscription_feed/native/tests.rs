use super::*;

fn post(raw: Value) -> ExplorePost {
    let mut fields = json!({
        "siteId":"fixture", "siteName":"Fixture", "remoteId":"7", "engine":"e621",
        "sourceUrl":"https://example.invalid/posts/7", "read":false, "favorited":false,
        "favoriteDeclined":false, "tags":[]
    });
    fields
        .as_object_mut()
        .unwrap()
        .extend(raw.as_object().unwrap().clone());
    ExplorePost::from_native_value(fields).unwrap()
}

fn pool(site_id: &str, name: &str) -> store::PoolSubscription {
    store::PoolSubscription {
        site_id: site_id.into(),
        site_name: "Fixture".into(),
        pool_id: "8".into(),
        name: name.into(),
        post_count: 2,
        cover_url: None,
    }
}

#[test]
fn reasons_keep_search_aliases_pool_names_and_furaffinity_uploaders() {
    let searches = ["Blue Eyes".into(), "old_artist".into(), "wolf".into()];
    let aliases = HashMap::from([("old_artist".into(), "new_artist".into())]);
    let pools = [
        pool("fixture", "Reading order"),
        pool("other", "Other site"),
    ];
    let tagged = post(json!({
        "tags":[{"tag":"blue_eyes","category":"general"}, {"tag":"new_artist","category":"artist"}],
        "poolIds":["8"]
    }));
    assert_eq!(
        reasons(&tagged, &searches, &aliases, &pools),
        ["Blue Eyes", "old_artist", "Reading order"]
    );
    let watched = post(json!({"engine":"furaffinity", "uploader":"~Avery  ","poolIds":["8"]}));
    assert_eq!(reasons(&watched, &searches, &aliases, &pools), ["Avery"]);
    let anonymous = post(json!({"engine":"furaffinity", "uploader":"~ "}));
    assert!(reasons(&anonymous, &searches, &aliases, &pools).is_empty());
}

#[tokio::test]
async fn native_subscriptions_use_saved_pages_cursors_reasons_and_unread() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(dir.path(), &dir.path().join("library")).unwrap();
    db.call(|c| {
        c.execute(
            "INSERT INTO user_booru_sites
             (id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at)
             VALUES ('fixture',?1,'Fixture','e621','https://fixture.example.invalid',0,1,0,'now','now')",
            [OWNER_ID],
        )?;
        crate::db::write_setting(c, "subscriptions.tags", &json!(["old_artist"]))?;
        store::save_pools(c, &[pool("fixture", "Reading order")])?;
        c.execute(
            "INSERT INTO tag_aliases (antecedent, consequent, source)
             VALUES ('old_artist','new_artist','custom')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let sites = chosen_sites(&db, &None).await.unwrap();
    // e621 prepares its saved queries locally. All rows are then marked recently read, so
    // opening the feed and its background sync use the same installed rows without HTTP.
    prepare(&db, &Transport::default(), &sites).await.unwrap();
    let latest = now();
    db.call(move |c| {
        c.execute("UPDATE subscription_searches SET tail_at=?1,synced_at=?2,done=1",
                  params![latest - 1, latest])?;
        save_posts(c, "fixture", &[
            (latest, json!({
                "remoteId":"2","fileUrl":"https://cdn.example.invalid/2.png",
                "description":null,"poolIds":["8"],"tags":[{"tag":"new_artist","category":"artist"}]
            })),
            (latest - 1, json!({"remoteId":"1","tags":[]})),
        ])?;
        c.execute(
            "INSERT INTO read_marks (scope,item_key,user_id,read_at)
             VALUES ('post','fixture:2',?1,'now')",
            [OWNER_ID],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let mut query = ExploreSubscriptionsQuery {
        limit: 1,
        ..Default::default()
    };
    let first = explore_subscriptions(&db, &query).await.unwrap();
    assert!(first.site_errors.is_empty());
    assert_eq!(first.posts[0].remote_id, "2");
    assert!(first.posts[0].read && !first.posts[0].needs_detail_text());
    assert_eq!(
        first
            .reasons
            .get(&("fixture".to_owned(), "2".to_owned()))
            .unwrap(),
        &["old_artist", "Reading order"]
    );
    let link = first.posts[0].file_url.as_deref().unwrap();
    let key = explore::media_key(&db).await.unwrap();
    assert_eq!(
        explore::verified_media(&key, link),
        Some(("fixture".into(), "https://cdn.example.invalid/2.png".into()))
    );
    assert_eq!(first.newest_at, Some(latest));
    assert!(first.has_more && first.next_cursor.is_some());

    query.cursor = first.next_cursor;
    let second = explore_subscriptions(&db, &query).await.unwrap();
    assert_eq!(second.posts[0].remote_id, "1");
    assert!(!second.has_more && second.next_cursor.is_none());
    assert!(second.reasons.is_empty());
    query.cursor = None;
    query.unread = true;
    let unread = explore_subscriptions(&db, &query).await.unwrap();
    assert_eq!(unread.posts.len(), 1);
    assert_eq!(unread.posts[0].remote_id, "1");

    assert_eq!(
        explore_subscriptions_new(&db, None, latest - 1, false)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        explore_subscriptions_new(&db, None, latest - 1, true)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        explore_subscriptions_new(&db, Some(&[]), latest - 1, false)
            .await
            .unwrap(),
        0
    );
    query.cursor = Some("invalid!".into());
    assert!(explore_subscriptions(&db, &query).await.is_err());
}

#[tokio::test]
async fn native_subscription_progress_keeps_idle_running_and_slow_states() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(dir.path(), &dir.path().join("library")).unwrap();
    assert_eq!(
        explore_subscriptions_progress(&db),
        ExploreSubscriptionsProgress::default()
    );
    *db.subscription_progress.lock().unwrap() = Some(SyncProgress {
        read: 1,
        total: 3,
        sites: vec!["A".into(), "B".into()],
        measured: vec!["A".into(), "B".into()],
        slow: vec!["A".into()],
    });
    let progress = explore_subscriptions_progress(&db);
    assert_eq!((progress.read, progress.total), (Some(1), Some(3)));
    assert_eq!(progress.sites.unwrap(), ["A", "B"]);
    assert_eq!(progress.slow_sites, ["A"]);
    assert!(!progress.slow_connection);
    db.subscription_progress
        .lock()
        .unwrap()
        .as_mut()
        .unwrap()
        .slow
        .push("B".into());
    assert!(explore_subscriptions_progress(&db).slow_connection);
}

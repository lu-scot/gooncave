use super::*;

#[tokio::test]
async fn saved_pool_page_preserves_positions_without_fetching_missing_pages() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    db.call(|c| {
        c.execute(
            "INSERT INTO user_booru_sites (id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at) VALUES ('site-a','device-owner','Fixture','e621','http://127.0.0.1:0',0,1,0,'now','now')",
            [],
        )?;
        Ok(())
    })
    .await
    .unwrap();
    let cached = json!({
        "id":"3", "name":"Fixture pool", "ids":["90", "30", "7", "22"],
        "posts":[{"remoteId":"30", "tags":[]}, {"remoteId":"7", "tags":[]}]
    });
    cache::put(
        &db,
        "pool:site-a:3:1",
        "pool",
        "application/json",
        cached.to_string().as_bytes(),
    )
    .await
    .unwrap();

    let page = explore_pool_saved_page(&db, "site-a", "3", 1).await.unwrap();
    assert_eq!(page.post_ids, ["90", "30", "7", "22"]);
    assert_eq!(
        page.posts
            .iter()
            .map(|p| (p.post.remote_id.as_str(), p.position))
            .collect::<Vec<_>>(),
        [("30", 2), ("7", 3)]
    );
    assert!(matches!(
        explore_pool_saved_page(&db, "site-a", "3", 2).await,
        Err(Error::Unavailable("No saved answer on this device."))
    ));

    let mut damaged = cached;
    damaged["posts"][0]["remoteId"] = json!("40");
    cache::put(
        &db,
        "pool:site-a:3:3",
        "pool",
        "application/json",
        damaged.to_string().as_bytes(),
    )
    .await
    .unwrap();
    assert!(matches!(
        explore_pool_saved_page(&db, "site-a", "3", 3).await,
        Err(Error::Storage(message)) if message == "A cached pool page is damaged."
    ));
}

#[tokio::test]
async fn saved_media_requires_a_valid_signature_and_never_fetches_a_missing_preview() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    db.call(|c| {
        c.execute(
            "INSERT INTO user_booru_sites (id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at) VALUES ('site-a','device-owner','Test','e621','https://e621.net',0,1,0,'now','now')",
            [],
        )?;
        Ok(())
    }).await.unwrap();
    let raw = "https://cdn.example.com/a.jpg";
    let key = media_key(&db).await.unwrap();
    let link = signed(&key, "site-a", &json!(raw));
    let url = Url::parse(&format!("http://localhost{}", link.as_str().unwrap())).unwrap();
    let query: QueryMap = url.query_pairs().into_owned().collect();
    assert!(matches!(load_saved_response(&db, query.clone()).await, Err(Error::Unavailable(_))));
    cache::put(&db, &format!("media:site-a:{raw}"), "media", "image/jpeg", b"saved picture")
        .await.unwrap();
    assert_eq!(load_saved_response(&db, query.clone()).await.unwrap().status(), StatusCode::OK);
    let mut invalid = query;
    invalid.insert("s".into(), "0".repeat(64));
    assert_eq!(load_saved_response(&db, invalid).await.unwrap().status(), StatusCode::FORBIDDEN);
}

#[test]
fn signed_media_links_preserve_video_extension_and_bind_site_and_address() {
    let key = b"fake-test-key";
    let value = signed(
        key,
        "site-a",
        &json!("https://cdn.example.com/movie.webm?version=2"),
    );
    let path = value.as_str().unwrap();
    assert!(path.starts_with("/explore/media/file.webm?"));
    let url = Url::parse(&format!("http://localhost{path}")).unwrap();
    let q: HashMap<_, _> = url.query_pairs().collect();
    let signature = signature(key, "site-a", &q["u"]);
    assert_eq!(
        q["s"],
        signature
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()
    );
    let key = hmac::Key::new(hmac::HMAC_SHA256, key);
    assert!(hmac::verify(&key, format!("site-b\0{}", q["u"]).as_bytes(), &signature).is_err());
    assert!(hmac::verify(&key, b"site-a\0https://example.com/other", &signature).is_err());
}
#[test]
fn furaffinity_and_gelbooru_html_keep_categories_and_reject_challenges() {
    let site = Site {
        id: "test".into(),
        name: "Test".into(),
        engine: "furaffinity".into(),
        base: "https://www.furaffinity.net".into(),
        username: None,
        key: None,
        cookie: None,
        enabled: true,
        public: Value::Null,
    };
    let html="<img id='submissionImg' data-fullview-src='//d.furaffinity.net/file.gif?x=1&amp;y=2' data-tags='u_test_artist test_artist s_canine s_all c_digital'><div class='submission-title'><h2>Neutral &amp; Title</h2></div><section class='submission-description-text'><p>Hello <strong>world</strong></p></section>";
    let p = fa_submission(&site, "7", html).unwrap();
    assert_eq!(p["title"], "Neutral & Title");
    assert_eq!(p["fileUrl"], "https://d.furaffinity.net/file.gif?x=1&y=2");
    let tags = p["tags"].as_array().unwrap();
    assert_eq!(tags.iter().filter(|t| t["tag"] == "test_artist").count(), 1);
    assert_eq!(
        tags.iter().find(|t| t["tag"] == "test_artist").unwrap()["category"],
        "artist"
    );
    assert!(fa_listing(
        &site,
        "<main id='pageid-browse'>Just a moment cf-chl-</main>"
    )
    .is_err());
    assert!(fa_submission(
        &site,
        "7",
        "<img id='submissionImg' src='https://evil.example/file.png'>"
    )
    .is_err());
    let tags=gel_tags("<li class='tag-type-artist'><a href='/index.php?page=wiki&amp;s=view&amp;search=test_artist'>Wiki</a></li><li class='tag-type-metadata'><a href='/index.php?search=digital'>Wiki</a></li>").unwrap();
    assert_eq!(
        tags,
        json!([{"tag":"test_artist","category":"artist"},{"tag":"digital","category":"meta"}])
    );
}
#[test]
fn a_site_that_answers_with_more_posts_than_asked_loses_none() {
    let ids = ["fa".to_owned(), "e621".to_owned()];
    let by_site = HashMap::from([
        (
            "fa".to_owned(),
            vec![json!("fa1"), json!("fa2"), json!("fa3")],
        ),
        ("e621".to_owned(), vec![json!("e1")]),
    ]);
    assert_eq!(
        alternate(&ids, &by_site),
        [json!("fa1"), json!("e1"), json!("fa2"), json!("fa3")]
    );
}

#[tokio::test]
async fn remote_motion_preview_encodes_a_gif_and_rejects_other_media() {
    let temp = tempfile::tempdir().unwrap();
    let temp = temp.path().join("temp");
    let gif = std::process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=64x48:rate=15:duration=1",
            "-f",
            "gif",
            "pipe:1",
        ])
        .output()
        .unwrap();
    assert!(gif.status.success());
    let (mime, bytes) = motion_preview(axum::http::Response::new(gif.stdout).into(), &temp)
        .await
        .unwrap();
    assert_eq!(mime, "video/webm");
    assert_eq!(&bytes[..4], &[0x1a, 0x45, 0xdf, 0xa3]);
    assert!(
        motion_preview(axum::http::Response::new("not a GIF").into(), &temp)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_kept_picture_stays_in_the_webview_like_a_streamed_one() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    let fetched = kept(&db, "media:site-a:x", "image/png".into(), b"png".to_vec());
    let reread = picture("image/png".into(), b"png".to_vec().into());
    for response in [fetched, reread] {
        assert_eq!(
            response.headers()[header::CACHE_CONTROL],
            SIGNED_MEDIA_CACHE
        );
    }
    // The picture is kept in the background; the folder must outlive that write.
    for _ in 0..100 {
        if cache::get(&db, "media:site-a:x").await.unwrap().is_some() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("the picture was not kept");
}

#[tokio::test]
async fn read_marks_are_batched_and_proxy_key_survives_restart() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let library = dir.path().join("library");
    let db = Database::open(&data, &library).unwrap();
    db.call(|c|{c.execute("INSERT INTO read_marks (scope,item_key,user_id,read_at) VALUES ('post','site-a:7','device-owner','now')",[])?;Ok(())}).await.unwrap();
    let key = media_key(&db).await.unwrap();
    let site = Site {
        id: "site-a".into(),
        name: "Test".into(),
        engine: "e621".into(),
        base: "https://e621.net".into(),
        username: None,
        key: None,
        cookie: None,
        enabled: true,
        public: Value::Null,
    };
    let p = json!({"remoteId":"7","previewUrl":"https://cdn.example.com/a.jpg","sampleUrl":null,"fileUrl":"https://cdn.example.com/a.webm","fileExt":"webm","favorited":null});
    let gif = json!({"remoteId":"9","previewUrl":"https://cdn.example.com/poster.jpg","sampleUrl":null,"fileUrl":"https://cdn.example.com/loop.gif","fileExt":"gif"});
    let decorated = decorate(&db, &site, vec![p.clone(), gif], &key)
        .await
        .unwrap();
    let link = decorated[1]["motionThumbnailUrl"].as_str().unwrap();
    assert!(link.ends_with("&motion=1"));
    assert_eq!(
        verified_media(&key, link),
        Some(("site-a".into(), "https://cdn.example.com/loop.gif".into()))
    );
    assert_eq!(decorated[0]["read"], true);
    assert_eq!(decorated[0]["favoriteDeclined"], false);
    db.call(|c| crate::favorites::decline(c, "site-a", "7", true))
        .await
        .unwrap();
    let declined = decorate(&db, &site, vec![p], &key).await.unwrap();
    assert_eq!(declined[0]["favoriteDeclined"], true);
    // Previews go through the core, which keeps them; the video file streams from the CDN.
    assert_eq!(decorated[0]["fileUrl"], "https://cdn.example.com/a.webm");
    assert_eq!(
        verified_media(&key, decorated[0]["previewUrl"].as_str().unwrap()),
        Some(("site-a".into(), "https://cdn.example.com/a.jpg".into()))
    );
    assert!(decorated[0]["matchPreviewUrl"]
        .as_str()
        .unwrap()
        .starts_with("/explore/media/"));
    let furaffinity = Site {
        engine: "furaffinity".into(),
        ..site
    };
    let p = json!({"remoteId":"8","previewUrl":"https://cdn.example.com/b.jpg","sampleUrl":null,"fileUrl":"https://cdn.example.com/b.png","fileExt":"png","favorited":null});
    let decorated = decorate(&db, &furaffinity, vec![p], &key).await.unwrap();
    assert!(decorated[0]["previewUrl"]
        .as_str()
        .unwrap()
        .starts_with("/explore/media/"));
    drop(db);
    let db = Database::open(&data, &library).unwrap();
    assert_eq!(media_key(&db).await.unwrap(), key);
}
#[tokio::test]
async fn a_post_from_a_site_without_categories_takes_the_vocabulary_categories() {
    // Rule34 sends every tag as general; Subscriptions, Explore and History all show posts
    // through `decorate`, so an artist the vocabulary knows is an artist on each of them.
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    db.call(|c| {
            c.execute("INSERT INTO tag_categories (tag,category) VALUES ('known_artist','artist'),('fox','species')", [])?;
            Ok(())
        })
        .await
        .unwrap();
    let key = media_key(&db).await.unwrap();
    let site = Site {
        id: "rule34".into(),
        name: "Rule34".into(),
        engine: "gelbooru".into(),
        base: "https://api.rule34.xxx".into(),
        username: None,
        key: None,
        cookie: None,
        enabled: true,
        public: Value::Null,
    };
    let post = json!({"remoteId":"1","previewUrl":"https://cdn.example.com/a.jpg","sampleUrl":null,"fileUrl":"https://cdn.example.com/a.png","fileExt":"png","favorited":null,
            "tags":[{"tag":"known_artist","category":"general"},{"tag":"Fox","category":"general"},{"tag":"unknown_tag","category":"general"},{"tag":"comic","category":"meta"}]});
    let decorated = decorate(&db, &site, vec![post], &key).await.unwrap();
    assert_eq!(
        decorated[0]["tags"],
        json!([{"tag":"known_artist","category":"artist"},{"tag":"Fox","category":"species"},{"tag":"unknown_tag","category":"general"},{"tag":"comic","category":"meta"}])
    );
}
#[test]
fn a_post_with_a_parent_and_children_finds_both_generations() {
    assert_eq!(
        group_searches("e621", "5", "4", true),
        vec![vec!["~id:4", "~parent:4", "~parent:5"]]
    );
    assert_eq!(
        group_searches("e621", "5", "4", false),
        vec![vec!["~id:4", "~parent:4"]]
    );
    assert_eq!(
        group_searches("danbooru", "5", "4", true),
        vec![vec!["parent:4"], vec!["parent:5"]]
    );
}
#[test]
fn pool_order_accepts_sparse_ids_and_rejects_invented_positions() {
    let p = pool(&json!({"id":3,"name":"neutral_set","post_ids":[7,3,12]})).unwrap();
    assert_eq!(p.ids, vec!["7", "3", "12"]);
    assert!(pool(&json!({"id":3,"name":"set","post_ids":["../secret"]})).is_err());
}

#[tokio::test]
async fn a_kept_group_shows_favorites_made_and_removed_here_since() {
    use crate::library::NOW;
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    let site = Site {
        id: "site-a".into(),
        name: "Test".into(),
        engine: "e621".into(),
        base: "https://e621.net".into(),
        username: None,
        key: None,
        cookie: None,
        enabled: true,
        public: Value::Null,
    };
    // The site's answer, kept from before either choice: nothing favorited but post 3.
    let kept = json!([
        {"remoteId":"1","previewUrl":"https://cdn.example.com/1.jpg","fileUrl":"https://cdn.example.com/1.jpg","favorited":false},
        {"remoteId":"2","previewUrl":"https://cdn.example.com/2.jpg","fileUrl":"https://cdn.example.com/2.jpg","favorited":false},
        {"remoteId":"3","previewUrl":"https://cdn.example.com/3.jpg","fileUrl":"https://cdn.example.com/3.jpg","favorited":true}
    ]);
    cache::put(
        &db,
        "relations:site-a:2:1:false",
        "relations",
        "application/json",
        kept.to_string().as_bytes(),
    )
    .await
    .unwrap();
    let provider = crate::booru_favorites::provider(&site);
    db.call(move |c| {
        c.execute_batch(&format!("
            INSERT INTO folders (id, user_id, path, type, status, created_at, updated_at)
              VALUES ('d', '{OWNER_ID}', '/library', 'LOCAL', 'ACTIVE', {NOW}, {NOW});
            INSERT INTO active_library_folders (id) VALUES ('d');
            INSERT INTO files (id, folder_id, path, size_bytes, mtime, sha256, media_type, location_type, created_at, updated_at)
              VALUES ('saved', 'd', '/library/1.jpg', 1, {NOW}, 'sha', 'IMAGE', 'LOCAL', {NOW}, {NOW});
            INSERT INTO favorite_items (user_id, provider, remote_id, file_path, source_url, created_at, updated_at)
              VALUES ('{OWNER_ID}', '{provider}', '1', '/library/1.jpg', 'https://e621.net/posts/1', {NOW}, {NOW});"))?;
        crate::favorites::decline(c, "site-a", "3", true)
    })
    .await
    .unwrap();
    let posts = group(
        &db,
        &Transport::default(),
        &site,
        "2",
        Some("1".into()),
        false,
    )
    .await
    .unwrap();
    let favorited: Vec<_> = posts.iter().map(|p| p["favorited"].clone()).collect();
    assert_eq!(favorited, [json!(true), json!(false), json!(false)]);
}

#[test]
fn explore_search_continues_full_pages_and_accounts_for_furaffinity_own_page_size() {
    assert!(handlers::can_continue(1, 40, "e621", 40));
    assert!(!handlers::can_continue(1, 40, "e621", 39));
    assert!(handlers::can_continue(9, 40, "furaffinity", 4));
    assert!(!handlers::can_continue(9, 40, "furaffinity", 0));
    assert!(!handlers::can_continue(1000, 40, "e621", 40));
}

#[tokio::test]
async fn native_explore_search_returns_provider_pages_and_loads_signed_previews() {
    if !booru_http::allows_local_sites(
        "explore::tests::native_explore_search_returns_provider_pages_and_loads_signed_previews",
    ) {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let video = format!("{base}/sample.mp4");
    let image = format!("{base}/preview.png");
    let fixture = Router::new()
        .route(
            "/posts.json",
            get(move |Query(q): Query<QueryMap>| {
                let image = image.clone();
                let video = video.clone();
                async move {
                    assert_eq!(q["tags"], "blue_sky");
                    assert_eq!(q["limit"], "1");
                    if q["page"] == "1" {
                        Json(json!({"posts":[{
                            "id":7, "file":{"url":video,"width":200,"height":120},
                            "preview":{"url":image}, "tags":{"general":["blue_sky"]},
                            "rating":"s"
                        }]}))
                    } else {
                        Json(json!({"posts":[]}))
                    }
                }
            }),
        )
        .route(
            "/sample.mp4",
            get(|| async { ([(header::CONTENT_TYPE, "video/mp4")], "fixture video bytes") }),
        )
        .route(
            "/offline/posts.json",
            get(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        )
        .route(
            "/preview.png",
            get(|| async { ([(header::CONTENT_TYPE, "image/png")], "fixture image bytes") }),
        );
    let server = tokio::spawn(async move { axum::serve(listener, fixture).await.unwrap() });
    db.call(move |conn| {
        let add = "INSERT INTO user_booru_sites
            (id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at)
            VALUES (?1,?2,?1,'e621',?3,0,?4,0,'now','now')";
        conn.execute(add, rusqlite::params!["Fixture", OWNER_ID, base, true])?;
        conn.execute(
            add,
            rusqlite::params!["Disabled", OWNER_ID, format!("{base}/disabled"), false],
        )?;
        conn.execute(
            add,
            rusqlite::params!["Offline", OWNER_ID, format!("{base}/offline"), true],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let sites = explore_sites(&db).await.unwrap();
    assert_eq!(sites.len(), 3);
    assert!(!sites[0].enabled);
    let mut query = ExploreQuery {
        tags: "blue_sky".into(),
        limit: 1,
        ..Default::default()
    };
    let page = explore_search(&db, &query).await.unwrap();
    assert_eq!(page.sites, ["Fixture", "Offline"]);
    assert_eq!(page.next_site_ids, ["Fixture"]);
    let [error] = page.site_errors.as_slice() else {
        panic!("Expected an offline site error")
    };
    assert_eq!(error.site_id, "Offline");
    assert_eq!(error.code.as_deref(), Some("SITE_OFFLINE"));
    let [post] = page.posts.as_slice() else {
        panic!("Expected the post from Fixture")
    };
    assert_eq!(post.remote_id, "7");
    assert_eq!(post.width, Some(200.));
    assert_eq!(post.tags[0].tag, "blue_sky");
    let image = explore_image(&db, post.preview_url.as_deref().unwrap())
        .await
        .unwrap();
    assert_eq!(image, b"fixture image bytes");
    let link = post.file_url.as_deref().unwrap();
    let path = explore_video(&db, link).await.unwrap();
    let original = path.to_path_buf();
    assert_eq!(std::fs::read(&path).unwrap(), b"fixture video bytes");
    assert_eq!(path.extension().unwrap(), "mp4");
    drop(path);
    assert!(!original.exists());
    assert!(explore_video(&db, post.preview_url.as_deref().unwrap())
        .await
        .is_err());
    assert!(explore_video(&db, "https://example.invalid/a.mp4")
        .await
        .is_err());
    assert!(explore_image(&db, link).await.is_err());
    query.page = 2;
    query.site_ids = Some(page.next_site_ids);
    let exhausted = explore_search(&db, &query).await.unwrap();
    assert!(exhausted.posts.is_empty());
    assert!(exhausted.next_site_ids.is_empty());
    query.site_ids = Some(vec![]);
    let empty = explore_search(&db, &query).await.unwrap();
    assert!(empty.sites.is_empty());
    server.abort();
}

#[tokio::test]
async fn native_explore_site_actions_follow_account_write_requirements() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    db.call(|conn| {
        let add = "INSERT INTO user_booru_sites
            (id,user_id,name,engine,base_url,username,api_key,session_cookie,
             is_preset,enabled,sort_order,created_at,updated_at)
            VALUES (?1,?2,?1,?3,?4,?5,?6,?7,0,?8,0,'now','now')";
        for (id, engine, user, key, cookie, enabled) in [
            (
                "e621",
                "e621",
                Some("fake-user"),
                Some("fake-key"),
                None,
                true,
            ),
            ("browse-only", "e621", None, None, None, true),
            (
                "disabled",
                "e621",
                Some("fake-user"),
                Some("fake-key"),
                None,
                false,
            ),
            (
                "gelbooru-read",
                "gelbooru",
                Some("1"),
                Some("fake-key"),
                None,
                true,
            ),
            (
                "gelbooru-write",
                "gelbooru",
                Some("1"),
                Some("fake-key"),
                Some("fake=session"),
                true,
            ),
        ] {
            conn.execute(
                add,
                rusqlite::params![
                    id,
                    OWNER_ID,
                    engine,
                    format!("https://{id}.example.invalid"),
                    user,
                    key,
                    cookie,
                    enabled
                ],
            )?;
        }
        Ok(())
    })
    .await
    .unwrap();

    let sites = explore_sites(&db).await.unwrap();
    let actions: HashMap<_, _> = sites
        .iter()
        .map(|site| {
            (
                site.id.as_str(),
                (site.can_favorite, site.can_vote, site.supports_vote),
            )
        })
        .collect();
    assert_eq!(
        actions,
        HashMap::from([
            ("e621", (true, true, true)),
            ("browse-only", (false, false, true)),
            ("disabled", (false, false, true)),
            ("gelbooru-read", (false, false, false)),
            ("gelbooru-write", (true, false, false)),
        ])
    );
}

#[tokio::test]
async fn native_explore_comments_read_the_shared_cache() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
    db.call(|conn| {
        let add = "INSERT INTO user_booru_sites
            (id,user_id,name,base_url,engine,enabled,is_preset,sort_order,created_at,updated_at)
            VALUES (?1,?2,?1,'https://' || ?1 || '.invalid',?3,1,0,0,'now','now')";
        conn.execute(add, rusqlite::params!["comment-fixture", OWNER_ID, "e621"])?;
        conn.execute(
            add,
            rusqlite::params!["unsupported-fixture", OWNER_ID, "szurubooru"],
        )?;
        Ok(())
    })
    .await
    .unwrap();

    let cached = json!([
        {"id":"7","author":"Fixture","body":"**First**","score":-1,"createdAt":"2026-03-01T10:00:00Z"},
        {"id":"10","author":"Anonymous","body":"Second","score":null,"createdAt":null}
    ]);
    cache::put(
        &db,
        "comments:comment-fixture:5",
        "comments",
        "application/json",
        &serde_json::to_vec(&cached).unwrap(),
    )
    .await
    .unwrap();

    let comments = explore_post_comments(&db, "comment-fixture", "5")
        .await
        .unwrap();
    let [first, second] = comments.as_slice() else {
        panic!("Expected two cached comments in their original order");
    };
    assert_eq!(
        (&*first.id, &*first.author, &*first.body),
        ("7", "Fixture", "**First**")
    );
    assert_eq!(first.score, Some(-1));
    assert_eq!(first.created_at.as_deref(), Some("2026-03-01T10:00:00Z"));
    assert_eq!(
        (&*second.id, &*second.author, &*second.body),
        ("10", "Anonymous", "Second")
    );
    assert!(second.score.is_none() && second.created_at.is_none());

    assert!(explore_post_comments(&db, "unsupported-fixture", "5")
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        explore_post_comments(&db, "comment-fixture", "../5").await,
        Err(Error::Invalid(message)) if message == "Supply a valid remoteId."
    ));
    assert!(matches!(
        explore_post_comments(&db, "removed-fixture", "5").await,
        Err(Error::Invalid(message)) if message == "This site is no longer configured."
    ));
}

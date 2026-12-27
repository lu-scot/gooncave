//! Followed pools.

use super::*;

/// Followed pools of sites that still exist; a deleted site takes its pools out of view.
pub(super) async fn pools(State(db): State<Database>) -> Result<Json<Value>> {
    let sites = boorus::sites(&db).await?;
    let pools = db.call(move |c| visible_pools(c, &sites)).await?;
    Ok(Json(json!({"pools":pools})))
}

pub(super) fn visible_pools(
    c: &rusqlite::Connection,
    sites: &[Site],
) -> Result<Vec<store::PoolSubscription>> {
    let sites: HashSet<_> = sites.iter().map(|s| s.id.as_str()).collect();
    Ok(store::pools(c)?
        .into_iter()
        .filter(|pool| sites.contains(pool.site_id.as_str()))
        .collect())
}

pub(super) fn pool_target(v: &Value) -> Result<(String, String)> {
    let site = text(v, "siteId", 100)?;
    let pool = booru_engines::id(&v["poolId"])
        .map_err(|_| Error::Invalid("Supply a valid poolId.".into()))?;
    Ok((site, pool))
}
pub(super) async fn follow_pool(State(db): State<Database>, p: Payload) -> Result<Json<Value>> {
    let (site_id, pool_id) = pool_target(&body(p)?)?;
    Ok(Json(json!({"pools": follow(&db, site_id, pool_id).await?})))
}

pub(super) async fn unfollow_pool(State(db): State<Database>, p: Payload) -> Result<Json<Value>> {
    let (site_id, pool_id) = pool_target(&body(p)?)?;
    Ok(Json(
        json!({"pools": unfollow(&db, &site_id, &pool_id).await?}),
    ))
}

/// The saved state for this pool, without asking the site or starting subscription sync.
pub async fn pool_followed(db: &Database, site_id: &str, pool_id: &str) -> Result<bool> {
    let (site_id, pool_id) = pool_target(&json!({"siteId":site_id,"poolId":pool_id}))?;
    if boorus::site(db, site_id.clone()).await?.is_none() {
        return Ok(false);
    }
    db.call(move |c| {
        Ok(store::pools(c)?
            .iter()
            .any(|pool| matches(pool, &site_id, &pool_id)))
    })
    .await
}

/// Follows a pool using provider metadata. Unfollowing only changes local storage.
pub async fn set_pool_followed(
    db: &Database,
    site_id: &str,
    pool_id: &str,
    followed: bool,
) -> Result<()> {
    let (site_id, pool_id) = pool_target(&json!({"siteId":site_id,"poolId":pool_id}))?;
    if followed {
        follow(db, site_id, pool_id).await?;
    } else {
        unfollow(db, &site_id, &pool_id).await?;
    }
    Ok(())
}

fn matches(pool: &store::PoolSubscription, site_id: &str, pool_id: &str) -> bool {
    pool.site_id == site_id && pool.pool_id == pool_id
}

async fn follow(
    db: &Database,
    site_id: String,
    pool_id: String,
) -> Result<Vec<store::PoolSubscription>> {
    let site = boorus::site(db, site_id.clone())
        .await?
        .ok_or_else(|| Error::Invalid("This site no longer exists. Reload Accounts.".into()))?;
    if !matches!(site.engine.as_str(), "e621" | "danbooru") {
        return Err(Error::Invalid("This site has no pools.".into()));
    }
    // Name and cover come from the booru, never from the caller.
    let (pool_id, name, post_count, cover_url) =
        explore::pool_summary(&Transport::default(), &site, &pool_id).await?;
    let followed = store::PoolSubscription {
        site_id,
        site_name: site.name,
        pool_id,
        name,
        post_count,
        cover_url,
    };
    db.call(move |c| {
        let tx = c.transaction()?;
        let mut pools = store::pools(&tx)?;
        if !pools
            .iter()
            .any(|p| matches(p, &followed.site_id, &followed.pool_id))
        {
            if pools.len() >= store::MAX_POOLS {
                return Err(Error::Invalid(format!(
                    "Follow at most {} pools.",
                    store::MAX_POOLS
                )));
            }
            pools.push(followed);
            store::save_pools(&tx, &pools)?;
        }
        tx.commit()?;
        Ok(pools)
    })
    .await
}
async fn unfollow(
    db: &Database,
    site_id: &str,
    pool_id: &str,
) -> Result<Vec<store::PoolSubscription>> {
    let (site_id, pool_id) = (site_id.to_owned(), pool_id.to_owned());
    db.call(move |c| {
        let tx = c.transaction()?;
        let mut pools = store::pools(&tx)?;
        let before = pools.len();
        pools.retain(|p| !matches(p, &site_id, &pool_id));
        if pools.len() != before {
            store::save_pools(&tx, &pools)?;
        }
        tx.commit()?;
        Ok(pools)
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn native_pool_follow_writes_provider_metadata_once_and_unfollows_locally() {
        if !crate::booru_http::allows_local_sites(
            "subscriptions::pools::tests::native_pool_follow_writes_provider_metadata_once_and_unfollows_locally",
        ) {
            return;
        }
        let app = Router::new().route(
            "/pools/7.json",
            get(|| async { Json(json!({"id":7,"name":"The_Fixture_Pool","post_ids":[]})) }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path(), &dir.path().join("library")).unwrap();
        db.call(move |c| {
            c.execute(
                "INSERT INTO user_booru_sites(id,user_id,name,engine,base_url,is_preset,enabled,sort_order,created_at,updated_at)
                VALUES ('fixture',?1,'Test Site','e621',?2,0,1,0,'now','now')",
                rusqlite::params![crate::db::OWNER_ID, base],
            )?;
            Ok(())
        })
        .await
        .unwrap();

        assert!(!pool_followed(&db, "fixture", "7").await.unwrap());
        assert!(set_pool_followed(&db, "fixture", "../7", true)
            .await
            .is_err());
        assert!(set_pool_followed(&db, "fixture", "8", true).await.is_err());
        set_pool_followed(&db, "fixture", "7", true).await.unwrap();
        set_pool_followed(&db, "fixture", "7", true).await.unwrap();
        assert!(pool_followed(&db, "fixture", "7").await.unwrap());
        assert!(!pool_followed(&db, "fixture", "8").await.unwrap());
        let entries = db.call(|c| store::pools(c)).await.unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "The Fixture Pool");
        assert_eq!(entries[0].site_name, "Test Site");
        server.abort();
        set_pool_followed(&db, "fixture", "7", false).await.unwrap();
        assert!(!pool_followed(&db, "fixture", "7").await.unwrap());
        set_pool_followed(&db, "fixture", "7", false).await.unwrap();
        assert!(db.call(|c| store::pools(c)).await.unwrap().is_empty());
    }
}

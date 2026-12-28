//! Favoriting and unfavoriting on a site, and resuming the ones that waited.

use super::*;

pub(super) async fn action_site(db: &Database, v: &Value) -> Result<(Site, String, String)> {
    let site_id = v["siteId"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 100)
        .ok_or_else(|| Error::Invalid("Choose a site.".into()))?;
    let id = engines::id(&v["remoteId"])
        .map_err(|_| Error::Invalid("Choose a valid post ID.".into()))?;
    let (site, revision) = boorus::site_with_favorite_revision(db, site_id.into())
        .await?
        .ok_or_else(|| Error::Invalid("Site not found. Reload Accounts.".into()))?;
    remote::require(&site, true)?;
    Ok((site, id, revision))
}
/// The site-side and bookkeeping half of a favorite; the local import follows it.
pub(super) async fn apply_favorite(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
    revision: &str,
) -> Result<()> {
    require_current_account(db, &site.id, revision).await?;
    crate::boorus::access::favorite(db, t, site, id, true).await?;
    require_current_account(db, &site.id, revision).await?;
    crate::subscription_feed::set_favorited(db, &site.id, id, true).await?;
    let (key, post) = (site.id.clone(), id.to_owned());
    db.call(move |c| decline(c, &key, &post, false)).await?;
    db.favorites
        .mark_removed(remote::provider(site), id, false)?;
    Ok(())
}
/// Finishes the favorites that were requested but whose import never completed, for instance
/// because the app closed right after the tap. A failure keeps the row for the next start,
/// unless no later try can work: the site deleted the post, or it has no file to save.
/// Returns whether there were pending rows to process.
pub async fn resume_explore_favorites(db: &Database) -> bool {
    resume_pending(db, &Transport::default()).await
}

pub(crate) async fn resume_pending(db: &Database, t: &Transport) -> bool {
    let rows = db
        .call(|c| {
            let mut statement = c.prepare(
                "SELECT p.site_id,p.remote_id,p.intent_id FROM pending_favorites p
                 JOIN user_booru_sites s ON s.user_id=p.user_id AND s.id=p.site_id
                 WHERE p.user_id=?1 AND p.intent_id IS NOT NULL
                   AND p.account_revision=s.favorite_account_revision AND s.enabled
                 ORDER BY p.requested_at",
            )?;
            let rows = statement
                .query_map(params![OWNER_ID], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            Ok(rows)
        })
        .await;
    let rows = match rows {
        Ok(rows) => rows,
        Err(error) => {
            eprintln!("Cannot read the favorites waiting to be imported: {error}");
            return false;
        }
    };
    let had_pending = !rows.is_empty();
    for (site_id, id, intent_id) in rows {
        if let Err(error) = resume_one(db, t, &site_id, &id, Some(&intent_id)).await {
            eprintln!("Cannot finish favorite {id} on {site_id}: {error}");
        }
    }
    had_pending
}
pub(super) async fn resume_one(
    db: &Database,
    t: &Transport,
    site_id: &str,
    id: &str,
    expected: Option<&str>,
) -> Result<()> {
    let writes = db.favorites.writes.lock().await;
    let (key, post) = (site_id.to_owned(), id.to_owned());
    let Some(intent) = db.call(move |c| pending(c, &key, &post)).await? else {
        return Ok(());
    };
    let Some((site, revision)) = boorus::site_with_favorite_revision(db, site_id.into()).await?
    else {
        return Ok(());
    };
    if revision != intent.revision || expected.is_some_and(|id| id != intent.id) {
        return Ok(());
    }
    let applied = apply_favorite(db, t, &site, id, &revision).await;
    drop(writes);
    let imported = match applied {
        Ok(()) => import_pending(db, t, &site, id, &intent).await,
        Err(error) => Err(error),
    };
    // A successful import retains the writes lock until its own intent is finished.
    let _imported = match imported {
        Ok(None) => return Ok(()),
        Ok(imported) => imported,
        Err(error)
            if matches!(error, Error::Gone(_)) || crate::favorite_library::cannot_save(&error) =>
        {
            eprintln!("Favorite {id} on {site_id} is not tried again: {error}");
            None
        }
        Err(error) => return Err(error),
    };
    finish_pending(db, site_id, id, &intent).await.map(|_| ())
}

/// Whether pending imports need manual reconciliation because their original account is unknown.
pub async fn favorite_imports_need_reconciliation(db: &Database) -> Result<bool> {
    db.call(|c| {
        Ok(c.query_row(
            "SELECT EXISTS(SELECT 1 FROM pending_favorites p
             LEFT JOIN user_booru_sites s ON s.user_id=p.user_id AND s.id=p.site_id
             WHERE p.user_id=?1 AND (p.intent_id IS NULL OR p.account_revision IS NOT s.favorite_account_revision)
               AND NOT EXISTS (SELECT 1 FROM favorite_items f
                                WHERE f.user_id=p.user_id AND f.provider=COALESCE(s.preset_key,p.site_id)
                                  AND f.remote_id=p.remote_id))",
            [OWNER_ID],
            |r| r.get(0),
        )?)
    }).await
}

pub(super) async fn favorite(
    State(db): State<Database>,
    p: std::result::Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>> {
    let v = body(p)?;
    let (site, id, revision) = action_site(&db, &v).await?;
    if v.get("autoVote").is_some_and(|v| !v.is_boolean()) {
        return Err(Error::Invalid("autoVote must be true or false.".into()));
    }
    if let Some(raw) = v.get("fileUrl") {
        let raw = raw
            .as_str()
            .filter(|s| s.len() <= 5000)
            .ok_or_else(|| Error::Invalid("Invalid file address.".into()))?;
        if !raw.starts_with("/explore/media/") {
            crate::booru_http::url(raw)?;
        }
    }
    let result = favorite_post(
        &db,
        &Transport::default(),
        &site,
        &id,
        &revision,
        v["autoVote"] == true,
    )
    .await?;
    match result {
        ExploreFavorite::Imported {
            file_id,
            vote_error,
        } => Ok(Json(
            json!({"ok":true,"fileId":file_id,"voteError":vote_error}),
        )),
        ExploreFavorite::PendingImport { message } => Err(Error::Remote(message)),
    }
}

#[derive(Clone, Debug)]
pub enum ExploreFavorite {
    Imported {
        file_id: String,
        vote_error: Option<String>,
    },
    PendingImport {
        message: String,
    },
}

pub(super) fn account_changed() -> Error {
    Error::Invalid("This account changed since you opened Explore. Open it again before changing its favorites.".into())
}

/// Marks a post as a favorite and imports its file from the authenticated site.
/// The revision is from the Explore site used when the person chose the action.
pub async fn favorite_explore_post(
    db: &Database,
    site_id: &str,
    remote_id: &str,
    revision: &str,
    auto_vote: bool,
) -> Result<ExploreFavorite> {
    let (site, id, current) =
        action_site(db, &json!({"siteId":site_id,"remoteId":remote_id})).await?;
    if revision != current {
        return Err(account_changed());
    }
    favorite_post(db, &Transport::default(), &site, &id, revision, auto_vote).await
}

pub(super) async fn favorite_post(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
    revision: &str,
    auto_vote: bool,
) -> Result<ExploreFavorite> {
    let writes = db.favorites.writes.lock().await;
    let (key, post, revision_for_db) = (site.id.clone(), id.to_owned(), revision.to_owned());
    let (intent, owed) = db
        .call(move |c| begin_pending(c, &key, &post, &revision_for_db))
        .await?;
    if let Err(error) = apply_favorite(db, t, site, id, revision).await {
        // An older request for the same account has its own pending import.
        if !owed {
            finish_pending(db, &site.id, id, &intent).await?;
        }
        return Err(error);
    }
    drop(writes);
    // Resolve media from the authenticated post, never from an arbitrary client-supplied URL.
    let imported = match import_pending(db, t, site, id, &intent).await {
        Ok(imported) => imported,
        Err(error) => {
            eprintln!(
                "[developer] Favorite {id} on {} could not be imported: {error}",
                site.id
            );
            return Ok(ExploreFavorite::PendingImport {
                message: "The remote favorite was saved, but its local copy could not be imported. It will be retried when the app next starts, or use Sync favorites in Accounts.".into(),
            });
        }
    };
    let Some(Imported {
        file_id,
        writes: _writes,
        ..
    }) = imported
    else {
        return Err(Error::Gone(
            "This favorite was removed while its file was downloading.".into(),
        ));
    };
    if !finish_pending(db, &site.id, id, &intent).await? {
        return Err(Error::Gone(
            "This favorite was removed while its file was downloading.".into(),
        ));
    }
    let vote_error = if auto_vote {
        crate::booru_votes::set(t, site, id, 1)
            .await
            .err()
            .map(|error| error.to_string())
    } else {
        None
    };
    Ok(ExploreFavorite::Imported {
        file_id,
        vote_error,
    })
}
pub(super) async fn unfavorite(
    State(db): State<Database>,
    p: std::result::Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>> {
    let v = body(p)?;
    let (site, id, revision) = action_site(&db, &v).await?;
    let result = unfavorite_post(&db, &Transport::default(), &site, &id, &revision).await?;
    Ok(Json(
        json!({"ok":true,"removedLocalFile":result.removed_local_file}),
    ))
}

#[derive(Clone, Copy, Debug)]
pub struct ExploreUnfavorite {
    pub removed_local_file: bool,
}

/// Removes a remote favorite and removes its local file if it is still a managed copy.
pub async fn unfavorite_explore_post(
    db: &Database,
    site_id: &str,
    remote_id: &str,
    revision: &str,
) -> Result<ExploreUnfavorite> {
    let (site, id, current) =
        action_site(db, &json!({"siteId":site_id,"remoteId":remote_id})).await?;
    if revision != current {
        return Err(account_changed());
    }
    unfavorite_post(db, &Transport::default(), &site, &id, revision).await
}

async fn unfavorite_post(
    db: &Database,
    transport: &Transport,
    site: &Site,
    id: &str,
    revision: &str,
) -> Result<ExploreUnfavorite> {
    let _guard = db.favorites.writes.lock().await;
    let (key, post, revision_for_db) = (site.id.clone(), id.to_owned(), revision.to_owned());
    db.call(move |c| {
        if !current_account(c, &key, &revision_for_db)? {
            return Err(account_changed());
        }
        clear_pending(c, &key, &post)
    })
    .await?;
    crate::boorus::access::favorite(db, transport, site, id, false).await?;
    require_current_account(db, &site.id, revision).await?;
    crate::subscription_feed::set_favorited(db, &site.id, id, false).await?;
    let (key, post) = (site.id.clone(), id.to_owned());
    db.call(move |c| decline(c, &key, &post, true)).await?;
    db.favorites
        .mark_removed(remote::provider(site), id, true)?;
    let removed_local_file = remove_local(db, site, id).await?;
    Ok(ExploreUnfavorite { removed_local_file })
}

//! Favoriting and unfavoriting on a site, and resuming the ones that waited.

use super::*;

pub(super) async fn action_site(db: &Database, v: &Value) -> Result<(Site, String)> {
    let site_id = v["siteId"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 100)
        .ok_or_else(|| Error::Invalid("Choose a site.".into()))?;
    let id = engines::id(&v["remoteId"])
        .map_err(|_| Error::Invalid("Choose a valid post ID.".into()))?;
    let site = boorus::site(db, site_id.into())
        .await?
        .ok_or_else(|| Error::Invalid("Site not found. Reload Accounts.".into()))?;
    remote::require(&site, true)?;
    Ok((site, id))
}
/// The site-side and bookkeeping half of a favorite; the local import follows it.
pub(super) async fn apply_favorite(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
) -> Result<()> {
    crate::boorus::access::favorite(db, t, site, id, true).await?;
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
                "SELECT site_id,remote_id FROM pending_favorites WHERE user_id=?1 ORDER BY requested_at",
            )?;
            let rows = statement
                .query_map(params![OWNER_ID], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?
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
    for (site_id, id) in rows {
        if let Err(error) = resume_one(db, t, &site_id, &id).await {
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
) -> Result<()> {
    let writes = db.favorites.writes.lock().await;
    // The person removed it since the list was read.
    if !is_pending(db, site_id, id).await? {
        return Ok(());
    }
    // Held until the record is cleared, so a new request for the same post keeps its own.
    let _imported;
    // The site was removed from Accounts: nothing left to finish.
    if let Some(site) = boorus::site(db, site_id.into()).await? {
        let applied = apply_favorite(db, t, &site, id).await;
        drop(writes);
        let finished = match applied {
            Ok(()) => import_pending(db, t, &site, id).await,
            Err(error) => Err(error),
        };
        match finished {
            Ok(None) => return Ok(()),
            Ok(imported) => _imported = imported,
            Err(error)
                if matches!(error, Error::Gone(_))
                    || crate::favorite_library::cannot_save(&error) =>
            {
                eprintln!("Favorite {id} on {site_id} is not tried again: {error}");
            }
            Err(error) => return Err(error),
        }
    }
    let (key, post) = (site_id.to_owned(), id.to_owned());
    db.call(move |c| set_pending(c, &key, &post, false)).await
}
pub(super) async fn favorite(
    State(db): State<Database>,
    p: std::result::Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>> {
    let v = body(p)?;
    let (site, id) = action_site(&db, &v).await?;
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

fn account_revision(site: &Site, revision: &str) -> Result<()> {
    if site.public["updatedAt"].as_str() == Some(revision) {
        Ok(())
    } else {
        Err(Error::Invalid("This account changed since you opened Explore. Open it again before changing its favorites.".into()))
    }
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
    let (site, id) = action_site(db, &json!({"siteId":site_id,"remoteId":remote_id})).await?;
    account_revision(&site, revision)?;
    favorite_post(db, &Transport::default(), &site, &id, auto_vote).await
}

pub(super) async fn favorite_post(
    db: &Database,
    t: &Transport,
    site: &Site,
    id: &str,
    auto_vote: bool,
) -> Result<ExploreFavorite> {
    let writes = db.favorites.writes.lock().await;
    // A favorite already owed from an earlier tap stays owed whatever this one does.
    let owed = is_pending(db, &site.id, id).await?;
    let (key, post) = (site.id.clone(), id.to_owned());
    db.call(move |c| set_pending(c, &key, &post, true)).await?;
    if let Err(error) = apply_favorite(db, t, site, id).await {
        // The site was never asked, or refused: this tap leaves nothing to finish later.
        if !owed {
            let (key, post) = (site.id.clone(), id.to_owned());
            db.call(move |c| set_pending(c, &key, &post, false)).await?;
        }
        return Err(error);
    }
    drop(writes);
    // Resolve media from the authenticated post, never from an arbitrary client-supplied URL.
    let imported = match import_pending(db, t, site, id).await {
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
    let (key, post) = (site.id.clone(), id.to_owned());
    db.call(move |c| set_pending(c, &key, &post, false)).await?;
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
    let (site, id) = action_site(&db, &v).await?;
    let result = unfavorite_post(&db, &Transport::default(), &site, &id).await?;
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
    let (site, id) = action_site(db, &json!({"siteId":site_id,"remoteId":remote_id})).await?;
    account_revision(&site, revision)?;
    unfavorite_post(db, &Transport::default(), &site, &id).await
}

async fn unfavorite_post(
    db: &Database,
    transport: &Transport,
    site: &Site,
    id: &str,
) -> Result<ExploreUnfavorite> {
    let _guard = db.favorites.writes.lock().await;
    let (key, post) = (site.id.clone(), id.to_owned());
    db.call(move |c| set_pending(c, &key, &post, false)).await?;
    crate::boorus::access::favorite(db, transport, site, id, false).await?;
    crate::subscription_feed::set_favorited(db, &site.id, id, false).await?;
    let (key, post) = (site.id.clone(), id.to_owned());
    db.call(move |c| decline(c, &key, &post, true)).await?;
    db.favorites
        .mark_removed(remote::provider(site), id, true)?;
    let removed_local_file = remove_local(db, site, id).await?;
    Ok(ExploreUnfavorite { removed_local_file })
}

//! The trash shared by every device, and deleting originals for good once it expires.

use super::*;

// ---- Trash -------------------------------------------------------------------------------

/// Forgets file rows whose originals were removed from disk on purpose. When no copy of the
/// content is left on this device, the file is recorded as already deleted for good: its row and
/// thumbnail are gone, so a trash entry could not restore the original, and the record stops
/// another device's records from bringing it back. Returns thumbnails no row uses any more.
pub(crate) fn forget_deleted(c: &mut Connection, ids: &[String]) -> Result<Vec<String>> {
    let tx = c.transaction()?;
    let mut hashes = Vec::new();
    for id in ids {
        if let Some(sha) = tx
            .query_row("SELECT sha256 FROM files WHERE id = ?1", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            hashes.push(sha);
        }
    }
    let orphans = library::forget_files(&tx, ids)?;
    for sha in hashes {
        tx.execute(
            &format!(
                "INSERT INTO trash (sha256, trashed_at) SELECT ?1, {}
                WHERE NOT EXISTS(SELECT 1 FROM files WHERE sha256 = ?1)
                ON CONFLICT(sha256) DO UPDATE SET trashed_at = excluded.trashed_at",
                purge_before()
            ),
            [sha],
        )?;
    }
    tx.commit()?;
    Ok(orphans)
}

/// Moves a file to the trash, or deletes it for good at once when the trash is off.
pub(crate) async fn delete(db: &Database, id: &str) -> Result<bool> {
    delete_checked(db, id, None).await
}

pub async fn delete_checked(
    db: &Database,
    id: &str,
    expected: Option<(String, bool)>,
) -> Result<bool> {
    let lookup = id.to_owned();
    let found = db
        .call(move |c| {
            let sha: Option<String> = c
                .query_row(
                    "SELECT f.sha256 FROM files f JOIN library_folders lf ON lf.id = f.folder_id WHERE f.id = ?1",
                    [lookup],
                    |r| r.get(0),
                )
                .optional()?;
            let trash = read_setting(c, TRASH_KEY, &json!(true))?.as_bool() != Some(false);
            Ok(sha.map(|sha| (sha, trash)))
        })
        .await?;
    let Some((sha, trash)) = found else {
        return Ok(false);
    };
    if expected.is_some_and(|(hash, enabled)| hash != sha || enabled != trash) {
        return Err(Error::Invalid(
            "The file or trash setting changed. Refresh the Library and confirm again.".into(),
        ));
    }
    if !trash {
        let folder = match sync::connected_folder(db).await {
            Ok(folder) => folder,
            Err(error) => {
                eprintln!("Cannot reach the sync folder to delete {sha}: {error}");
                None
            }
        };
        purge_one(db, folder.as_ref(), &sha).await?;
        return Ok(true);
    }
    unfavorite(db, &sha).await?;
    // The duplicate policy deletes a copy under this lock, after checking that the file it keeps
    // is not in the trash.
    let _writes = db.favorites.writes.lock().await;
    db.call(move |c| {
        c.execute(
            &format!(
                "INSERT INTO trash (sha256, trashed_at) VALUES (?1, {NOW})
                ON CONFLICT(sha256) DO UPDATE SET trashed_at = excluded.trashed_at"
            ),
            [sha],
        )?;
        Ok(())
    })
    .await?;
    Ok(true)
}

/// SQL that is false for a row of `files f` replaced by a better copy: its favorites moved to the
/// copy, and the sites keep them. Another device may still point them at it until its sync pass
/// moves them.
const NOT_REPLACED: &str = "f.sha256 NOT IN (SELECT old_sha256 FROM file_replacements)";

/// Removes a deleted file from its booru favorites now rather than when the trash empties, so
/// the site matches what the person did.
pub(super) async fn unfavorite(db: &Database, sha: &str) -> Result<()> {
    let lookup = sha.to_owned();
    let paths: Vec<String> = db
        .call(move |c| {
            let mut s = c.prepare(&format!(
                "SELECT DISTINCT f.path FROM files f
                 JOIN favorite_items fi ON fi.user_id = ?2 AND fi.file_path = f.path
                 WHERE f.sha256 = ?1 AND {NOT_REPLACED}"
            ))?;
            let rows = s
                .query_map(params![lookup, OWNER_ID], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        })
        .await?;
    let _writes = db.favorites.writes.lock().await;
    for path in paths {
        favorite_library::reverse_before_delete(db, Path::new(&path)).await?;
    }
    Ok(())
}

/// Deletes for good every file whose time in the trash is over.
pub(super) async fn purge(db: &Database, folder: Option<&Folder>) -> Result<()> {
    let reverse: Vec<String> = boorus::sites(db)
        .await?
        .iter()
        .filter(|s| s.public["siteReverseSyncEnabled"] == true)
        .map(booru_favorites::provider)
        .collect();
    let reverse = json!(reverse).to_string();
    // Files trashed while their favorites were left for the trash to remove, or whose removal failed.
    let trashed: Vec<String> = db
        .call(move |c| {
            let mut s = c.prepare(&format!(
                "SELECT DISTINCT t.sha256 FROM trash t JOIN files f ON f.sha256 = t.sha256
                 JOIN favorite_items fi ON fi.user_id = ?1 AND fi.file_path = f.path
                 WHERE t.trashed_at > {} AND fi.provider IN (SELECT value FROM json_each(?2))",
                purge_before()
            ))?;
            let rows = s
                .query_map(params![OWNER_ID, reverse], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        })
        .await?;
    for sha in trashed {
        let failed = &db.originals.unfavorite_failed;
        if failed
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&sha)
        {
            continue;
        }
        if let Err(error) = unfavorite(db, &sha).await {
            eprintln!("Cannot remove the favorites of deleted file {sha}: {error}");
            failed.lock().unwrap_or_else(|p| p.into_inner()).insert(sha);
        }
    }
    let expired: Vec<String> = db
        .call(|c| {
            let mut s = c.prepare(&format!(
                "SELECT sha256 FROM trash WHERE trashed_at <= {} AND sha256 IN (SELECT sha256 FROM files)",
                purge_before()
            ))?;
            let rows = s
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        })
        .await?;
    // One file that cannot be purged, such as a booru that refuses the unfavorite, must not
    // hold back the others or the rest of the worker's pass.
    for sha in expired {
        if let Err(error) = purge_one(db, folder, &sha).await {
            eprintln!("Cannot delete {sha} for good yet: {error}");
        }
    }
    Ok(())
}

/// Runs the shared Trash pass at startup and once a minute without starting originals transfer.
pub async fn watch_trash(db: Database, mut changed: impl FnMut() + Send) {
    use std::sync::atomic::Ordering;

    loop {
        let previous = db.library_version.load(Ordering::Relaxed);
        let folder = match sync::connected_folder(&db).await {
            Ok(folder) => folder,
            Err(error) => {
                eprintln!(
                    "[developer] Could not reach the sync folder while purging Trash: {error}"
                );
                None
            }
        };
        if let Err(error) = purge(&db, folder.as_ref()).await {
            eprintln!("[developer] Could not purge expired Trash: {error}");
        }
        if db.library_version.load(Ordering::Relaxed) != previous {
            changed();
        }
        tokio::time::sleep(PERIOD).await;
    }
}

/// Deletes from the sync folder the originals and thumbnails of files deleted for good. A device
/// that was offline when it purged a file leaves its copy behind; this removes it.
pub(super) async fn purge_folder(db: &Database, folder: &Folder, listing: &Listing) -> Result<()> {
    let expired: HashSet<String> = db
        .call(|c| {
            let mut s = c.prepare(&format!(
                "SELECT sha256 FROM trash WHERE trashed_at <= {} AND sha256 NOT IN (SELECT sha256 FROM files)",
                purge_before()
            ))?;
            let rows = s
                .query_map([], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        })
        .await?;
    let mut removed = false;
    for (sha, name) in &listing.media {
        if expired.contains(sha) {
            folder.delete(&format!("{MEDIA}{name}")).await?;
            removed = true;
        }
    }
    for (sha, name) in &listing.thumbs {
        if expired.contains(sha) {
            folder.delete(&format!("{THUMBS}{name}")).await?;
            removed = true;
        }
    }
    if removed {
        forget_listing(db);
    }
    Ok(())
}

async fn verify_local_copy(db: &Database, id: &str, path: &Path, sha: &str) -> Result<bool> {
    let checked = path.to_owned();
    let digest = tokio::task::spawn_blocking(move || {
        if !checked.try_exists()? {
            return Ok(None);
        }
        library::sha256_of(&checked).map(Some)
    })
    .await
    .map_err(|error| Error::Storage(error.to_string()))??;
    let Some(digest) = digest else {
        return Ok(false);
    };
    if digest != sha {
        let (id, expected) = (id.to_owned(), sha.to_owned());
        // A replacement may have the same size and timestamp. Force the next scan to hash it.
        db.call(move |c| {
            c.execute(
                "UPDATE files SET mtime = '' WHERE id = ?1 AND sha256 = ?2",
                params![id, expected],
            )?;
            Ok(())
        })
        .await?;
        return Err(Error::Storage(
            "A file changed on disk. Scan the Library again before deleting it.".into(),
        ));
    }
    Ok(true)
}

async fn remove_local_copy(db: &Database, id: &str, path: &Path, sha: &str) -> Result<()> {
    // Removing favorites can wait on a remote site. A second check protects a replacement while
    // we were waiting, and only the rows for originals already gone are reconciled on failure.
    if !verify_local_copy(db, id, path, sha).await? {
        return Ok(());
    }
    match tokio::fs::remove_file(path).await {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => {
            eprintln!("Cannot delete {}: {error}", path.display());
            Err(Error::Storage("GoonCave could not delete the file from disk. Check that the library folder is writable, then try again.".into()))
        }
    }
}

/// Removes the file from its booru favorites, then deletes every copy on this device and the
/// folder's original. A favorite that cannot be removed keeps the file for the next try.
pub(super) async fn purge_one(db: &Database, folder: Option<&Folder>, sha: &str) -> Result<()> {
    // Copy discovery and row cleanup must not race a library scan or duplicate replacement.
    let scan = db.scan.lock.write().await;
    let writes = db.favorites.writes.lock().await;
    let lookup = sha.to_owned();
    let copies: Vec<(String, String, String, String)> = db
        .call(move |c| {
            let mut s = c.prepare(
                "SELECT f.id, f.path, folders.path, f.location_type FROM files f
                 JOIN folders ON folders.id = f.folder_id WHERE f.sha256 = ?1",
            )?;
            let rows = s
                .query_map([lookup], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            Ok(rows)
        })
        .await?;
    let mut local = Vec::new();
    for (id, path, root, location) in &copies {
        if location == "LOCAL" {
            let path = db
                .library()
                .resolve_file(Path::new(root), Path::new(path))?;
            verify_local_copy(db, id, &path, sha).await?;
            local.push((id.clone(), path));
        }
    }
    let check = sha.to_owned();
    let replaced: bool = db
        .call(move |c| {
            Ok(c.query_row(
                "SELECT EXISTS(SELECT 1 FROM file_replacements WHERE old_sha256 = ?1)",
                [check],
                |r| r.get(0),
            )?)
        })
        .await?;
    if !replaced {
        for (_, path, _, _) in &copies {
            favorite_library::reverse_before_delete(db, Path::new(path)).await?;
        }
    }
    let mut ids = Vec::new();
    let mut failure = None;
    for (id, path) in local {
        if let Err(error) = remove_local_copy(db, &id, &path, sha).await {
            failure = Some(error);
            break;
        }
        ids.push(id);
    }
    let complete = failure.is_none();
    if complete {
        ids = copies.into_iter().map(|(id, ..)| id).collect();
    }
    let kept = sha.to_owned();
    let orphans = db
        .call(move |c| {
            let tx = c.transaction()?;
            let orphans = library::forget_files(&tx, &ids)?;
            if complete {
                tx.execute("DELETE FROM kept_files WHERE sha256 = ?1", [&kept])?;
                tx.execute(
                    &format!("INSERT INTO trash (sha256, trashed_at) VALUES (?1, {})
                              ON CONFLICT(sha256) DO UPDATE SET trashed_at = MIN(trashed_at,excluded.trashed_at)",
                              purge_before()),
                    [&kept],
                )?;
            }
            tx.commit()?;
            Ok(orphans)
        })
        .await?;
    drop(writes);
    drop(scan);
    library::remove_thumbnails(&db.library().thumbnails, orphans).await;
    if let Some(error) = failure {
        return Err(error);
    }
    // The folder copy goes now when the folder answers; otherwise the next pass of any device
    // removes it (see `purge_folder`).
    if let Some(folder) = folder {
        let removed = async {
            let listing = listing(db, folder, false).await?;
            if let Some(name) = listing.media.get(sha) {
                folder.delete(&format!("{MEDIA}{name}")).await?;
            }
            if let Some(name) = listing.thumbs.get(sha) {
                folder.delete(&format!("{THUMBS}{name}")).await?;
            }
            forget_listing(db);
            Result::Ok(())
        }
        .await;
        if let Err(error) = removed {
            eprintln!("Cannot delete {sha} from the sync folder yet: {error}");
        }
    }
    crate::duplicate_policy::notify(db, "local-library-changed").await;
    Ok(())
}

//! Manual backups: exporting and importing every record as one file.

use super::*;

/// Maximum size of a manually imported compressed backup.
pub const MAX_BACKUP_BYTES: usize = 1 << 30;

/// Exports all shared records in the same format as a downloaded backup.
pub async fn export_backup(db: &Database) -> Result<Vec<u8>> {
    db.call(|c| backup_file(c)).await
}

/// Imports a compressed backup without deleting local records. Waits for any running sync cycle.
pub async fn import_backup_bytes(
    db: &Database,
    bytes: impl AsRef<[u8]> + Send + 'static,
) -> Result<Value> {
    if bytes.as_ref().len() > MAX_BACKUP_BYTES {
        return Err(Error::Invalid("This backup is too large to import.".into()));
    }
    let _running = db.sync.running.lock().await;
    let worker = db.clone();
    let result = db
        .call(move |c| import_backup(c, &worker.sync, bytes.as_ref()))
        .await?;
    db.sync.wake.notify_one();
    Ok(result)
}

// ---- Manual backups ----------------------------------------------------------------------

/// Imports a backup file as changes made now, so its records win over what this device and
/// the folder hold. Deletion markers are dropped: an import adds and updates, and never deletes.
/// Records of files this device lacks wait for them.
pub(crate) fn import_backup(c: &mut Connection, job: &Job, bytes: &[u8]) -> Result<Value> {
    let at = now();
    let staged = (|| {
        let tx = c
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| Stop::Sink(e.into()))?;
        tx.execute_batch(STAGE).map_err(|e| Stop::Sink(e.into()))?;
        parse_each(bytes, &mut |record| match record.data {
            Some(_) => {
                let at = change_time(&record.kind, record.data.as_deref(), &at);
                stage(&tx, &Remote { at, ..record })
            }
            None => Ok(()),
        })?;
        merge_staged(&tx).map_err(Stop::Sink)?;
        tx.commit().map_err(|e| Stop::Sink(e.into()))
    })();
    match staged {
        Ok(()) => {}
        Err(Stop::Sink(error)) => return Err(error),
        Err(Stop::Unreadable(Unreadable::Damaged)) => return Err(Error::Invalid("This file is not a GoonCave backup, or it is damaged.".into())),
        Err(Stop::Unreadable(Unreadable::Newer)) => return Err(Error::Invalid("This backup comes from a newer GoonCave. Update GoonCave on this device, then import it again.".into())),
    }
    let applied = apply_pending(c, job)?;
    let waiting: i64 = c.query_row(crate::files::WAITING_BY_CAUSE, [], |r| r.get(0))?;
    Ok(json!({"applied": applied, "waiting": waiting}))
}

/// Every shared record of this device as a backup file, with the time of its last known change.
pub(crate) fn backup_file(c: &Connection) -> Result<Vec<u8>> {
    let device = Device::load(c)?;
    let local = export(c, &device)?;
    let known = stored(c)?;
    let at = now();
    let mut records: Vec<(&(String, String), &String, &str)> = local
        .iter()
        .map(|(id, data)| {
            let when = match known.get(id) {
                Some(Stored {
                    data: Some(old),
                    at: stamped,
                    ..
                }) if old == data => stamped.as_str(),
                _ => at.as_str(),
            };
            (id, data, when)
        })
        .collect();
    let mut removed = HashSet::new();
    for ((kind, key), record) in &known {
        if kind == "file" && record.applied == 3 {
            removed.extend(parts(key)?.into_iter().next());
        }
    }
    removed.retain(|sha| !device.files.contains_key(sha));
    // Records waiting for a file this device lacks still belong to the library; those of a file
    // removed with its site do not, and an import would bring the file back.
    for (id, record) in &known {
        let Some(data) = record.data.as_ref() else {
            continue;
        };
        if record.applied == 1 || local.contains_key(id) {
            continue;
        }
        if FILE_KINDS.contains(&id.0.as_str())
            && parts(&id.1)?
                .first()
                .is_some_and(|sha| removed.contains(sha))
        {
            continue;
        }
        records.push((id, data, record.at.as_str()));
    }
    records.sort_by(|a, b| a.0.cmp(b.0));
    let mut pack = Pack::new()?;
    for ((kind, key), data, at) in records {
        pack.push(kind, key, Some(data), at)?;
    }
    pack.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn manual_backup_round_trip_updates_shared_settings_and_rejects_damaged_files() {
        let root = tempfile::tempdir().unwrap();
        let source = Database::open(
            &root.path().join("source-data"),
            &root.path().join("source-library"),
        )
        .unwrap();
        let target = Database::open(
            &root.path().join("target-data"),
            &root.path().join("target-library"),
        )
        .unwrap();
        source
            .call(|c| write_setting(c, "trash.enabled", &json!(true)))
            .await
            .unwrap();
        target
            .call(|c| write_setting(c, "trash.enabled", &json!(false)))
            .await
            .unwrap();
        let bytes = export_backup(&source).await.unwrap();
        let result = import_backup_bytes(&target, bytes).await.unwrap();
        assert!(result["applied"].as_u64().unwrap() > 0);
        assert_eq!(result["waiting"], 0);
        assert_eq!(
            target
                .call(|c| read_setting(c, "trash.enabled", &Value::Null))
                .await
                .unwrap(),
            json!(true)
        );
        assert!(matches!(
            import_backup_bytes(&target, b"damaged".to_vec()).await,
            Err(Error::Invalid(_))
        ));
        assert_eq!(
            target
                .call(|c| read_setting(c, "trash.enabled", &Value::Null))
                .await
                .unwrap(),
            json!(true)
        );
    }
}

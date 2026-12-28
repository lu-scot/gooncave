use super::super::android_runtime::vm;
use super::{media, read_paths, stage, Database, PathBuf, Refusal, Report};
use jni::{
    errors::{Error, Result as JavaResult},
    jni_sig, jni_str,
    objects::{JObject, JString, JValue},
    Env,
};
use std::{fs::File, os::fd::FromRawFd};
use tokio::runtime::Handle;

fn string<'a>(env: &mut Env<'a>, obj: JObject<'a>) -> JavaResult<String> {
    env.cast_local::<JString>(obj)?.try_to_string(env)
}

fn query<T>(
    env: &mut Env,
    resolver: &JObject,
    uri: &JObject,
    columns: &[&str],
    read: impl FnOnce(&mut Env, &JObject) -> JavaResult<T>,
) -> JavaResult<Option<T>> {
    let projection = env.new_object_array(
        columns.len() as i32,
        jni_str!("java/lang/String"),
        JObject::null(),
    )?;
    for (i, column) in columns.iter().enumerate() {
        let value = env.new_string(column)?;
        projection.set_element(env, i, &value)?;
    }
    let null = JObject::null();
    let cursor=env.call_method(
        resolver,
        jni_str!("query"),
        jni_sig!("(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;"),
        &[uri.into(),(&projection).into(),(&null).into(),(&null).into(),(&null).into()],
    )?.l()?;
    if cursor.is_null() {
        return Ok(None);
    }
    let result = read(env, &cursor);
    if result.is_err() {
        env.exception_clear();
    }
    env.call_method(&cursor, jni_str!("close"), jni_sig!("()V"), &[])?;
    result.map(Some)
}

fn field(env: &mut Env, cursor: &JObject, index: i32) -> JavaResult<String> {
    let value = env
        .call_method(
            cursor,
            jni_str!("getString"),
            jni_sig!("(I)Ljava/lang/String;"),
            &[JValue::Int(index)],
        )?
        .l()?;
    if value.is_null() {
        Ok(String::new())
    } else {
        string(env, value)
    }
}

fn document(
    env: &mut Env,
    resolver: &JObject,
    uri: &JObject,
) -> JavaResult<(File, String, String)> {
    let mime = env
        .call_method(
            resolver,
            jni_str!("getType"),
            jni_sig!("(Landroid/net/Uri;)Ljava/lang/String;"),
            &[uri.into()],
        )?
        .l()?;
    let mime = env.cast_local::<JString>(mime)?;
    let kind = mime.try_to_string(env)?;
    if !media(&kind) {
        return Err(Error::WrongObjectType);
    }
    let map = env
        .call_static_method(
            jni_str!("android/webkit/MimeTypeMap"),
            jni_str!("getSingleton"),
            jni_sig!("()Landroid/webkit/MimeTypeMap;"),
            &[],
        )?
        .l()?;
    let ext = env
        .call_method(
            &map,
            jni_str!("getExtensionFromMimeType"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/String;"),
            &[(&mime).into()],
        )?
        .l()?;
    let ext = string(env, ext)?;
    let name = query(env, resolver, uri, &["_display_name"], |env, cursor| {
        if env
            .call_method(cursor, jni_str!("moveToFirst"), jni_sig!("()Z"), &[])?
            .z()?
        {
            field(env, cursor, 0)
        } else {
            Ok(String::new())
        }
    })?
    .unwrap_or_default();
    Ok((open_descriptor(env, resolver, uri, "r")?, name, ext))
}

fn open_descriptor(
    env: &mut Env,
    resolver: &JObject,
    uri: &JObject,
    mode: &str,
) -> JavaResult<File> {
    let mode = env.new_string(mode)?;
    let descriptor = env
        .call_method(
            resolver,
            jni_str!("openFileDescriptor"),
            jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/os/ParcelFileDescriptor;"),
            &[uri.into(), (&mode).into()],
        )?
        .l()?;
    let fd = env
        .call_method(&descriptor, jni_str!("detachFd"), jni_sig!("()I"), &[])?
        .i()?;
    if fd < 0 {
        return Err(Error::WrongObjectType);
    }
    // detachFd transfers ownership to the caller, including for provider pipes.
    Ok(unsafe { File::from_raw_fd(fd) })
}
pub(in crate::app) fn open_picked_document(
    path: &std::path::Path,
    write: bool,
) -> Result<File, String> {
    let address = path
        .to_str()
        .filter(|s| s.starts_with("content://"))
        .ok_or("Choose a document in Android Files.")?;
    vm()?
        .attach_current_thread_for_scope(|env| -> JavaResult<_> {
            let result = (|| {
                let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
                if raw.is_null() {
                    return Err(Error::WrongObjectType);
                }
                // Borrow the current Activity only for the content resolver lookup.
                let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                let resolver = env
                    .call_method(
                        &*activity,
                        jni_str!("getContentResolver"),
                        jni_sig!("()Landroid/content/ContentResolver;"),
                        &[],
                    )?
                    .l()?;
                let value = env.new_string(address)?;
                let uri = env
                    .call_static_method(
                        jni_str!("android/net/Uri"),
                        jni_str!("parse"),
                        jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                        &[(&value).into()],
                    )?
                    .l()?;
                open_descriptor(env, &resolver, &uri, if write { "wt" } else { "r" })
            })();
            if result.is_err() {
                env.exception_clear();
            }
            result
        })
        .map_err(|error| error.to_string())
}

struct Batch {
    db: Database,
    report: Report,
}

impl Batch {
    fn refuse(&mut self, reason: String) {
        self.report.rejected.push(Refusal {
            name: "Selected file".into(),
            reason,
        });
    }

    fn add(&mut self, env: &mut Env, resolver: &JObject, uri: &JObject, cache: &str) {
        let result = (|| -> Result<(), String> {
            let (file, name, ext) = document(env, resolver, uri).map_err(|_| {
                env.exception_clear();
                "Cannot read this media document".to_owned()
            })?;
            let dir = tempfile::tempdir_in(cache).map_err(|e| e.to_string())?;
            let staged = stage(
                file,
                dir.path(),
                &name,
                &ext,
                gooncave_core::files::MAX_UPLOAD_BYTES as u64,
            )?;
            let result = Handle::current().block_on(read_paths(&self.db, vec![staged]));
            if let Err(e) = dir.close() {
                self.refuse(format!("Cannot clear import cache — {e}"))
            }
            let item = result?;
            self.report.uploaded.extend(item.uploaded);
            self.report.rejected.extend(item.rejected);
            Ok(())
        })();
        if let Err(reason) = result {
            self.refuse(reason)
        }
    }

    fn folder(
        &mut self,
        env: &mut Env,
        resolver: &JObject,
        uri: &JObject,
        cache: &str,
    ) -> JavaResult<()> {
        let contract = jni_str!("android/provider/DocumentsContract");
        let id = env
            .call_static_method(
                contract,
                jni_str!("getTreeDocumentId"),
                jni_sig!("(Landroid/net/Uri;)Ljava/lang/String;"),
                &[uri.into()],
            )?
            .l()?;
        let children = env
            .call_static_method(
                contract,
                jni_str!("buildChildDocumentsUriUsingTree"),
                jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;"),
                &[uri.into(), (&id).into()],
            )?
            .l()?;
        query(
            env,
            resolver,
            &children,
            &["document_id", "mime_type"],
            |env, cursor| {
                while env
                    .call_method(cursor, jni_str!("moveToNext"), jni_sig!("()Z"), &[])?
                    .z()?
                {
                    // Each row creates local references. Release them before reading the next row.
                    env.with_local_frame(32, |env| -> JavaResult<()> {
                        if !media(&field(env, cursor, 1)?) {
                            return Ok(());
                        }
                        let id = env
                            .call_method(
                                cursor,
                                jni_str!("getString"),
                                jni_sig!("(I)Ljava/lang/String;"),
                                &[JValue::Int(0)],
                            )?
                            .l()?;
                        if id.is_null() {
                            self.refuse("Missing document ID".into());
                            return Ok(());
                        }
                        let child = env
                            .call_static_method(
                                contract,
                                jni_str!("buildDocumentUriUsingTree"),
                                jni_sig!("(Landroid/net/Uri;Ljava/lang/String;)Landroid/net/Uri;"),
                                &[uri.into(), (&id).into()],
                            )?
                            .l()?;
                        self.add(env, resolver, &child, cache);
                        Ok(())
                    })?;
                }
                Ok(())
            },
        )?
        .ok_or(Error::WrongObjectType)
    }

    fn select(&mut self, path: PathBuf) -> Result<(), String> {
        let address = path
            .to_str()
            .filter(|s| s.starts_with("content://"))
            .ok_or("Select a media document")?;
        vm()?
            .attach_current_thread_for_scope(|env| -> JavaResult<_> {
                let result = (|| {
                    let raw: jni::sys::jobject = makepad_android_state::get_activity().cast();
                    if raw.is_null() {
                        return Err(Error::WrongObjectType);
                    }
                    // Borrow Makepad's global reference only for this activity lookup.
                    let activity = unsafe { env.as_cast_raw::<JObject>(&raw)? };
                    let resolver = env
                        .call_method(
                            &*activity,
                            jni_str!("getContentResolver"),
                            jni_sig!("()Landroid/content/ContentResolver;"),
                            &[],
                        )?
                        .l()?;
                    let dir = env
                        .call_method(
                            &*activity,
                            jni_str!("getCacheDir"),
                            jni_sig!("()Ljava/io/File;"),
                            &[],
                        )?
                        .l()?;
                    let cache = env
                        .call_method(
                            &dir,
                            jni_str!("getAbsolutePath"),
                            jni_sig!("()Ljava/lang/String;"),
                            &[],
                        )?
                        .l()?;
                    let cache = string(env, cache)?;
                    let package = env
                        .call_method(
                            &*activity,
                            jni_str!("getPackageName"),
                            jni_sig!("()Ljava/lang/String;"),
                            &[],
                        )?
                        .l()?;
                    let own = format!("{}.fileprovider", string(env, package)?);
                    let value = env.new_string(address)?;
                    let uri = env
                        .call_static_method(
                            jni_str!("android/net/Uri"),
                            jni_str!("parse"),
                            jni_sig!("(Ljava/lang/String;)Landroid/net/Uri;"),
                            &[(&value).into()],
                        )?
                        .l()?;
                    let authority = env
                        .call_method(
                            &uri,
                            jni_str!("getAuthority"),
                            jni_sig!("()Ljava/lang/String;"),
                            &[],
                        )?
                        .l()?;
                    if string(env, authority)? == own {
                        return Err(Error::WrongObjectType);
                    }
                    let contract = jni_str!("android/provider/DocumentsContract");
                    let tree = env
                        .call_static_method(
                            contract,
                            jni_str!("isTreeUri"),
                            jni_sig!("(Landroid/net/Uri;)Z"),
                            &[(&uri).into()],
                        )?
                        .z()?;
                    if tree
                        && !env
                            .call_static_method(
                                contract,
                                jni_str!("isDocumentUri"),
                                jni_sig!("(Landroid/content/Context;Landroid/net/Uri;)Z"),
                                &[(&*activity).into(), (&uri).into()],
                            )?
                            .z()?
                    {
                        self.folder(env, &resolver, &uri, &cache)
                    } else {
                        self.add(env, &resolver, &uri, &cache);
                        Ok(())
                    }
                })();
                if result.is_err() {
                    env.exception_clear();
                }
                result
            })
            .map_err(|_| "Cannot open the selected file or folder".into())
    }
}

pub(super) async fn import(db: &Database, paths: Vec<PathBuf>) -> Result<Report, String> {
    let mut batch = Batch {
        db: db.clone(),
        report: Report::default(),
    };
    tokio::task::spawn_blocking(move || {
        for path in paths {
            if let Err(reason) = batch.select(path) {
                batch.refuse(reason)
            }
        }
        batch.report
    })
    .await
    .map_err(|e| e.to_string())
}

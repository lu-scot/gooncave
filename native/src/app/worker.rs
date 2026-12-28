use super::animation::{Animation, Frame};
use super::explore::collection;
use super::explore::detail::{Media, MediaKind};
use crate::explore;
use crate::library::{page_with_blacklist, Page};
use crate::{
    completion::{suggest, Suggestion},
    query::{Order, Preferences, Query},
};
use gooncave_core::{db::Database, eprintln};
use makepad_widgets::{image_cache::ImageBuffer, makepad_platform::thread::SignalToUI};
use std::{
    collections::{HashMap, HashSet},
    io::Cursor,
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc,
    },
};
use tokio::{sync::Semaphore, task::JoinHandle};

pub(super) const EXPLORE_THUMB_LIMIT: usize = 4;

pub enum Request {
    IssueReport(u64, super::settings::report::Job),
    Shortcuts(u64, super::settings::shortcuts::Job),
    FileSources(u64, super::settings::file_sources::Job),
    Backup(super::settings::backup::Job),
    ReloadBackupPreferences,
    StopLibrarySync,
    UpdateCheck,
    UpdateInstall,
    UpdateDismiss(String),
    DeviceSync(u64, super::settings::device_sync::Job),
    OriginalSettings(super::settings::storage::Job),
    #[cfg(any(target_os = "android", target_os = "ios"))]
    ShareOriginal(String),
    #[cfg(target_os = "ios")]
    ShareSourceLink(String),
    SaveSource(String, std::path::PathBuf),
    Sources(String, Option<Vec<super::sources::Favorite>>, bool, bool),
    PostVote(super::explore::vote::Write),
    PostFavorite(super::explore::favorite::Write),
    SiteRefresh(super::accounts::refresh::Command),
    Favorites(super::accounts::favorites::Command),
    EditBlacklist(usize, super::following::Job),
    Following(usize, super::following::Job),
    FollowingCover(usize, String),
    CancelFollowingCovers,
    Accounts(usize, Box<super::accounts::Job>),
    CancelAccountProbe,
    Appearance(crate::appearance::Appearance),
    Save(super::settings::Change),
    ChangeTrash(super::trash::Change),
    TrashPage(usize, usize),
    Batch(super::bulk::Batch),
    Import(Vec<PathBuf>),
    #[cfg(any(target_os = "ios", target_os = "android"))]
    ImportShared,
    #[cfg(target_os = "ios")]
    ImportPhotos,
    OpenFolder,
    LibraryOpened(String, Option<usize>),
    SetKeep(String, String, bool),
    ExploreRead(Vec<explore::Post>),
    RemoveHistory(usize, Vec<String>),
    OpenHistoryFile(usize, usize, String),
    ExploreSites(usize),
    SubscriptionCount(usize, Vec<String>, i64, bool),
    ExploreSearch(usize, Box<explore::Stream>),
    ExploreGalleryFavorites(usize, usize, Vec<explore::Post>),
    ExploreThumb(usize, usize, String, bool),
    Pool(usize, usize, collection::Read),
    BeginPool(usize),
    ClosePool,
    ExploreRelations(usize, usize, Box<explore::Post>),
    RelatedThumb(usize, usize, usize, String),
    ExploreMetadata(usize, usize, String, String, bool, bool),
    ExploreComments(usize, usize, String, String),
    ExploreDetailMedia(usize, usize, String, MediaKind),
    CloseExploreDetail,
    CloseExplore,
    Blacklist(String, bool),
    Subscribe(String, bool, bool),
    SubscribeSearch(String),
    ViewerStar(String),
    ViewerDelete(String, super::trash::Change),
    RefreshTags(usize, String),
    RemoveTag(usize, String, String),
    AddTag(usize, String, String, String),
    Tags(usize, String),
    Suggest(usize, String, bool),
    SaveOrder(Order),
    QualityProgress,
    Tagging(super::settings::tagging::Job),
    CacheUsage,
    MatchingImages(usize, gooncave_core::MatchingAction),
    Recent(Option<String>),
    SaveUnread(bool),
    Page(usize, Query, usize),
    ResolveOriginal(usize, String),
    Original(usize, std::path::PathBuf),
    Advance(usize),
    ReleaseOriginal(String),
    Thumb(usize, usize, String),
}
pub enum Reply {
    IssueReport(u64, Result<super::settings::report::Report, String>),
    Shortcuts(u64, Result<super::settings::shortcuts::Bindings, String>),
    FileSources(u64, Result<super::settings::file_sources::Outcome, String>),
    LibrarySyncStopped,
    UpdateChecked(gooncave_core::app_update::AppUpdate, Option<String>),
    UpdateInstalled(Result<gooncave_core::app_update::Install, String>),
    DeviceSync(
        u64,
        Result<super::settings::device_sync::Outcome, String>,
        bool,
    ),
    Backup(Result<super::settings::backup::Outcome, String>),
    OriginalSettings(Result<super::settings::storage::Outcome, String>),
    #[cfg(any(target_os = "android", target_os = "ios"))]
    ShareFinished(Result<(), String>),
    SourceSaved(Result<(), String>),
    Sources(String, bool, Box<super::sources::Report>),
    FileKeep(usize, Result<gooncave_core::FileKeep, String>),
    Kept(String, Result<gooncave_core::FileKeep, String>),
    EditedBlacklist(
        usize,
        Box<Result<super::following::blacklist::Saved, String>>,
    ),
    PostVote(Box<super::explore::vote::ResultMessage>),
    PostFavorite(Box<super::explore::favorite::ResultMessage>),
    SiteRefresh(Box<Result<super::accounts::refresh::Outcome, String>>),
    FavoritesStarted,
    Favorites(Box<Result<gooncave_core::FavoritesSyncStatus, String>>),
    Following(usize, Box<Result<super::following::Outcome, String>>),
    FollowingCover(usize, String, Result<ImageBuffer, String>),
    Accounts(usize, Box<Result<super::accounts::Outcome, String>>),
    Appearance(Result<crate::appearance::Appearance, String>),
    Saved(Result<super::settings::Change, String>),
    TrashSetting(Result<bool, String>),
    TrashChanged(Result<String, String>),
    TrashPurged,
    Edited(
        (
            super::imports::Notice,
            std::collections::HashMap<String, super::viewer_actions::StarFields>,
        ),
    ),
    Imported(Result<(bool, Vec<super::imports::Notice>), String>),
    #[cfg(any(target_os = "ios", target_os = "android"))]
    SharedImported(Result<(bool, Vec<super::imports::Notice>), String>),
    Tagging(Result<super::settings::tagging::Status, String>),
    QualityProgress(Result<Box<super::settings::Quality>, String>),
    CacheUsage(Result<u64, String>),
    MatchingImages(usize, Result<gooncave_core::MatchingResult, String>),
    Recent(Vec<String>),
    Notice(String),
    HistoryRemoved(usize, Vec<String>, Option<String>),
    HistoryFile(usize, usize, Result<crate::library::File, String>),
    SubscriptionCount(usize, Result<usize, String>),
    ExploreSites(
        usize,
        Result<(Vec<explore::Site>, gooncave_core::ExploreReadPreferences), String>,
    ),
    ExplorePage(usize, Box<explore::Stream>, Result<explore::Load, String>),
    ExploreGalleryFavorites(usize, usize, Result<Vec<String>, String>),
    ExploreThumb(usize, usize, Result<ImageBuffer, String>),
    Pool(usize, usize, collection::Response),
    ExploreRelations(
        usize,
        usize,
        Result<Vec<gooncave_core::ExploreRelatedPost>, String>,
    ),
    RelatedThumb(usize, usize, usize, Result<ImageBuffer, String>),
    ExploreTags(usize, usize, Result<gooncave_core::ExplorePostTags, String>),
    ExploreText(usize, usize, Result<gooncave_core::ExplorePostText, String>),
    ExploreComments(
        usize,
        usize,
        Result<Vec<gooncave_core::ExploreComment>, String>,
    ),
    ExploreDetailMedia(usize, usize, Result<Media, String>),
    Blacklist(Vec<String>, bool, Option<String>),
    Subscriptions(HashSet<String>, HashSet<String>, Option<String>),
    ViewerStar(String, Result<super::viewer_actions::Vote, String>),
    ViewerDeleted(String, Result<String, String>),
    Indexed,
    ScanDone(bool),
    Preferences(Preferences),
    TagChanged(usize, Result<super::tags::Panel, String>),
    TagAdded(usize, String, Result<(), String>),
    Tags(usize, Result<super::tags::Panel, String>),
    Suggestions(usize, Result<Vec<Suggestion>, String>),
    Page(usize, Result<Page, String>),
    Video(usize, PathBuf),
    OriginalPath(usize, Result<std::path::PathBuf, String>),
    Original(usize, Result<ImageBuffer, String>),
    Motion(usize, Result<Option<Frame>, String>),
    Thumb(usize, usize, Result<ImageBuffer, String>),
    Error(String),
}
pub struct Worker {
    pub send: Sender<Request>,
    recv: Receiver<Reply>,
}

fn decode(dir: &Path, name: &str) -> Result<ImageBuffer, String> {
    let file = Path::new(name)
        .file_name()
        .ok_or("Invalid thumbnail name")?;
    decode_file(&dir.join(file))
}

fn decode_file(path: &Path) -> Result<ImageBuffer, String> {
    let pixels = super::picture::read(path)?.into_rgba8();
    ImageBuffer::new(&pixels, pixels.width() as usize, pixels.height() as usize)
        .map_err(|e| format!("{e:?}"))
}

fn explore_picture(bytes: Vec<u8>, detail: bool) -> Result<ImageBuffer, String> {
    const THUMB_EDGE: u32 = 512;
    const DETAIL_EDGE: u32 = 4096;
    let edge = if detail { DETAIL_EDGE } else { THUMB_EDGE };
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(if detail { 8192 } else { 4096 });
    limits.max_image_height = Some(if detail { 8192 } else { 4096 });
    limits.max_alloc = Some(if detail {
        128 * 1024 * 1024
    } else {
        32 * 1024 * 1024
    });
    reader.limits(limits);
    let image = reader.decode().map_err(|error| error.to_string())?;
    let pixels = if image.width().max(image.height()) > edge {
        image.thumbnail(edge, edge).into_rgba8()
    } else {
        image.into_rgba8()
    };
    ImageBuffer::new(&pixels, pixels.width() as usize, pixels.height() as usize)
        .map_err(|error| format!("{error:?}"))
}

pub(super) async fn load_explore_picture(
    detail: bool,
    db: &Database,
    url: &str,
    slots: Arc<Semaphore>,
) -> Result<ImageBuffer, String> {
    let permit = slots
        .acquire_owned()
        .await
        .map_err(|error| error.to_string())?;
    let bytes = explore::image(db, url)
        .await
        .map_err(|error| error.to_string())?;
    tokio::task::spawn_blocking(move || {
        // Keep the slot while decoding even if this search is cancelled.
        let _permit = permit;
        explore_picture(bytes, detail)
    })
    .await
    .map_err(|error| format!("Could not decode Explore preview. {error}"))?
}

#[derive(Default)]
struct ExploreJobs {
    generation: Option<usize>,
    sites: Option<JoinHandle<()>>,
    search: Option<JoinHandle<()>>,
    gallery_matches: Option<JoinHandle<()>>,
    detail: Option<JoinHandle<()>>,
    metadata: tokio::task::JoinSet<()>,
    pool: tokio::task::JoinSet<()>,
    comments: Option<JoinHandle<()>>,
    thumbs: HashMap<usize, JoinHandle<()>>,
}

impl ExploreJobs {
    fn close_detail(&mut self) {
        self.metadata.abort_all();
        if let Some(task) = self.comments.take() {
            task.abort();
        }
        if let Some(task) = self.detail.take() {
            task.abort();
        }
    }

    fn reset(&mut self, generation: Option<usize>) {
        self.close_detail();
        self.pool.abort_all();
        if let Some(task) = self.gallery_matches.take() {
            task.abort();
        }
        if let Some(task) = self.search.take() {
            task.abort();
        }
        for (_, task) in self.thumbs.drain() {
            task.abort();
        }
        self.generation = generation;
    }

    fn close(&mut self) {
        if let Some(task) = self.sites.take() {
            task.abort();
        }
        self.reset(None);
    }
}

impl Drop for ExploreJobs {
    fn drop(&mut self) {
        self.close();
    }
}

async fn subscription_reply(
    db: &Database,
    tags: HashSet<String>,
    message: Option<String>,
) -> Reply {
    match gooncave_core::subscription_searches(db).await {
        Ok(searches) => Reply::Subscriptions(tags, searches, message),
        Err(error) => Reply::Notice(format!("Could not read saved searches. {error}")),
    }
}

#[derive(Default)]
struct OriginalTasks(HashMap<String, JoinHandle<()>>);

impl OriginalTasks {
    fn spawn(
        &mut self,
        rt: &tokio::runtime::Runtime,
        id: String,
        work: impl std::future::Future<Output = ()> + Send + 'static,
    ) {
        self.0.retain(|_, task| !task.is_finished());
        let previous = self.0.remove(&id);
        let next = rt.spawn(async move {
            if let Some(task) = previous {
                if let Err(error) = task.await {
                    eprintln!(
                        "[developer] A previous original operation ended unexpectedly: {error}"
                    );
                }
            }
            work.await;
        });
        self.0.insert(id, next);
    }
}

fn lock_library(root: &Path) -> Result<std::fs::File, String> {
    use std::fs::{File, TryLockError};

    let detail =
        |error| format!("Could not lock this library. Check its folder permissions. {error}");
    std::fs::create_dir_all(root).map_err(detail)?;
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(root.join(".library.lock"))
        .map_err(detail)?;
    #[cfg(not(target_os = "android"))]
    let lock = file.try_lock();
    #[cfg(target_os = "android")]
    let lock = {
        use std::{io, os::fd::AsRawFd};

        // Rust's File::try_lock does not support Android. The kernel releases this flock
        // when the worker drops the file, including on process exit.
        loop {
            if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
                break Ok(());
            }
            let error = io::Error::last_os_error();
            match error.kind() {
                io::ErrorKind::Interrupted => continue,
                io::ErrorKind::WouldBlock => break Err(TryLockError::WouldBlock),
                _ => break Err(TryLockError::Error(error)),
            }
        }
    };
    match lock {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(
            "This library is already open in GoonCave. Switch to its window or close it first."
                .into(),
        ),
        Err(TryLockError::Error(error)) => Err(detail(error)),
    }
}

fn check_update(rt: &tokio::runtime::Runtime, db: &Database, responses: &Sender<Reply>) {
    let db = db.clone();
    let responses = responses.clone();
    rt.spawn(async move {
        let (update, dismissed) = tokio::join!(
            gooncave_core::app_update::check(&db),
            gooncave_core::app_update::closed_notice(&db),
        );
        let dismissed = dismissed
            .map_err(|error| {
                eprintln!("[developer] Could not read the dismissed release notice: {error}");
            })
            .unwrap_or_default();
        if responses
            .send(Reply::UpdateChecked(update, dismissed))
            .is_ok()
        {
            SignalToUI::set_ui_signal();
        }
    });
}

fn run(
    root: PathBuf,
    system_cache: Option<PathBuf>,
    requests: Receiver<Request>,
    responses: &Sender<Reply>,
) -> Result<(), String> {
    let _library_lock = lock_library(&root)?;
    #[cfg(target_os = "ios")]
    {
        gooncave_core::decoder::register(Box::new(crate::media::Native));
        crate::ios_browser::start();
    }
    #[cfg(target_os = "android")]
    {
        super::android_runtime::initialize_tls()?;
        gooncave_core::credentials::register(super::android_runtime::credential);
        gooncave_core::decoder::register(Box::new(super::picture::Pictures));
    }
    #[cfg(target_os = "linux")]
    crate::browser::register(root.join("data").join("browser"));
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let _guard = rt.enter();
    let data = root.join("data");
    let system_cache = system_cache
        .filter(|directory| directory.is_absolute())
        .map(|directory| {
            let sites = directory.join("sites");
            std::fs::create_dir_all(&sites).map(|()| sites)
        })
        .transpose();
    let fallback_cache = data.join("cache");
    let cache = system_cache
        .as_ref()
        .ok()
        .and_then(Option::as_deref)
        .unwrap_or(&fallback_cache);
    let db = Database::open_with_cache(&data, &root.join("library"), cache)
        .map_err(|error| error.to_string())?;
    if let Err(error) = system_cache {
        eprintln!("[developer] Site cache unavailable in the system cache directory: {error}");
    }
    #[cfg(target_os = "ios")]
    {
        crate::ios_background::attach(&db);
        crate::transfers::attach(&db);
    }
    let mut animation: Option<Animation> = None;
    let mut original_tasks = OriginalTasks::default();
    if responses
        .send(Reply::TrashSetting(
            rt.block_on(gooncave_core::trash_enabled(&db))
                .map_err(|e| e.to_string()),
        ))
        .is_err()
    {
        return Ok(());
    }
    let data = root.join("data");
    if responses
        .send(Reply::Appearance(
            crate::appearance::Appearance::load(&data).map_err(|e| e.to_string()),
        ))
        .is_err()
    {
        return Ok(());
    }
    let preferences = rt.block_on(Preferences::load(&db))?;
    let mut blacklist = preferences.blacklist.clone();
    if responses.send(Reply::Preferences(preferences)).is_err() {
        return Ok(());
    }
    check_update(&rt, &db, responses);
    let subscriptions = match rt.block_on(gooncave_core::subscription_tags(&db)) {
        Ok(tags) => rt.block_on(subscription_reply(&db, tags, None)),
        Err(error) => Reply::Notice(format!("Could not load subscriptions. {error}")),
    };
    if responses.send(subscriptions).is_err() {
        return Ok(());
    }
    SignalToUI::set_ui_signal();
    let progress = responses.clone();
    let updates = responses.clone();
    let (initial_scan, scan_completed) = tokio::sync::oneshot::channel();
    let mut initial_scan = Some(initial_scan);
    let mut last_update = None;
    rt.spawn(gooncave_core::library::watch(
        db.clone(),
        move || {
            // Coalesce imports so scanning a folder does not trigger a page query per file.
            if last_update.is_none_or(|last: std::time::Instant| last.elapsed().as_secs() >= 1)
                && progress.send(Reply::Indexed).is_ok()
            {
                last_update = Some(std::time::Instant::now());
                SignalToUI::set_ui_signal();
            }
        },
        move |result| {
            let first = initial_scan.take();
            let reply = match result {
                Ok(changed) if changed || first.is_some() => Some(Reply::ScanDone(changed)),
                Ok(_) => None,
                Err(error) if first.is_some() => {
                    Some(Reply::Error(format!("Cannot scan library: {error}")))
                }
                Err(error) => {
                    eprintln!("Library scan failed: {error}");
                    None
                }
            };
            if reply.is_some_and(|reply| updates.send(reply).is_ok()) {
                SignalToUI::set_ui_signal();
            }
            if let Some(first) = first {
                let _ = first.send(());
            }
        },
    ));
    let mut writes = rt.spawn(async move {
        let _ = scan_completed.await;
    });
    let library = db.clone();
    let updates = responses.clone();
    rt.spawn(async move {
        match gooncave_core::favorite_imports_need_reconciliation(&library).await {
            Ok(true) => {
                if updates.send(Reply::Notice(
                    "Some earlier favorite downloads need the original account. Sign in to it and choose Sync favorites in Accounts.".into(),
                )).is_ok() {
                    SignalToUI::set_ui_signal();
                }
            }
            Ok(false) => {}
            Err(error) => {
                eprintln!("[developer] Could not check for earlier favorite downloads: {error}");
            }
        }
        if gooncave_core::resume_explore_favorites(&library).await
            && updates.send(Reply::Indexed).is_ok()
        {
            SignalToUI::set_ui_signal();
        }
    });
    let updates = responses.clone();
    rt.spawn(gooncave_core::watch_trash(db.clone(), move || {
        if updates.send(Reply::TrashPurged).is_ok() {
            SignalToUI::set_ui_signal();
        }
    }));
    rt.spawn(gooncave_core::run_favorites_sync(db.clone()));
    rt.spawn(gooncave_core::run_matching_images(db.clone()));
    rt.spawn(gooncave_core::watch_best_quality(db.clone()));
    rt.spawn(gooncave_core::watch_tagging(db.clone()));
    rt.spawn(gooncave_core::run_explore_subscriptions(db.clone()));
    let library = db.clone();
    let updates = responses.clone();
    rt.spawn(async move {
        loop {
            gooncave_core::wait_for_favorites_start(&library).await;
            if updates.send(Reply::FavoritesStarted).is_err() {
                break;
            }
            SignalToUI::set_ui_signal();
        }
    });
    rt.spawn(gooncave_core::watch_file_sources(db.clone()));
    let (sync_shutdown, sync_close) = tokio::sync::oneshot::channel();
    let mut sync_task = Some((
        sync_shutdown,
        rt.spawn(gooncave_core::watch_library_sync(db.clone(), sync_close)),
    ));
    let mut explore_jobs = ExploreJobs::default();
    let detail_slot = Arc::new(Semaphore::new(1));
    let preview_slots = Arc::new(Semaphore::new(EXPLORE_THUMB_LIMIT));
    let mut account_probe: Option<JoinHandle<()>> = None;
    let mut following_covers = tokio::task::JoinSet::new();
    for request in requests {
        for jobs in [&mut explore_jobs.metadata, &mut explore_jobs.pool] {
            while let Some(joined) = jobs.try_join_next() {
                if joined.is_err_and(|e| e.is_panic()) {
                    eprintln!("[developer] An Explore detail task stopped unexpectedly");
                }
            }
        }
        while let Some(joined) = following_covers.try_join_next() {
            if joined.is_err_and(|e| e.is_panic()) {
                eprintln!("[developer] A subscription cover task stopped unexpectedly");
            }
        }
        let reply = match request {
            Request::BeginPool(id) => {
                explore_jobs.close();
                explore_jobs.reset(Some(id));
                continue;
            }
            Request::ClosePool => {
                explore_jobs.pool.abort_all();
                continue;
            }
            Request::Pool(generation, token, read) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                let library = db.clone();
                let slots = preview_slots.clone();
                let updates = responses.clone();
                let kind = read.scope();
                let task = async move {
                    let result = read.run(&library, slots).await;
                    if updates.send(Reply::Pool(generation, token, result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                };
                match kind {
                    collection::Scope::Detail => {
                        explore_jobs.metadata.spawn_on(task, rt.handle());
                    }
                    collection::Scope::Grid => {
                        explore_jobs.pool.spawn_on(task, rt.handle());
                    }
                    collection::Scope::Write => {
                        rt.spawn(task);
                    }
                }
                continue;
            }
            Request::PostVote(write) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let reply = write.run(&library).await;
                    if updates.send(Reply::PostVote(Box::new(reply))).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::PostFavorite(write) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let reply = write.run(&library).await;
                    if updates.send(Reply::PostFavorite(Box::new(reply))).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::SiteRefresh(command) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = command.run(&library).await;
                    if updates.send(Reply::SiteRefresh(Box::new(result))).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::Favorites(command) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = command.run(&library).await;
                    if updates.send(Reply::Favorites(Box::new(result))).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::CancelAccountProbe => {
                if let Some(task) = account_probe.take() {
                    task.abort();
                }
                continue;
            }
            Request::CancelFollowingCovers => {
                following_covers.abort_all();
                continue;
            }
            Request::FollowingCover(id, url) => {
                let library = db.clone();
                let slots = preview_slots.clone();
                let updates = responses.clone();
                following_covers.spawn_on(
                    async move {
                        let result = load_explore_picture(false, &library, &url, slots).await;
                        if updates.send(Reply::FollowingCover(id, url, result)).is_ok() {
                            SignalToUI::set_ui_signal();
                        }
                    },
                    rt.handle(),
                );
                continue;
            }
            Request::EditBlacklist(id, job) => {
                let result = rt.block_on(job.run_blacklist(&db));
                if let Ok(saved) = &result {
                    let changed = blacklist.gallery() != saved.list.gallery();
                    blacklist = saved.list.clone();
                    if responses
                        .send(Reply::Blacklist(saved.list.tags.clone(), changed, None))
                        .is_err()
                    {
                        return Ok(());
                    }
                }
                Reply::EditedBlacklist(id, Box::new(result))
            }
            Request::Following(id, job) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = job.run(&library).await.map_err(|e| e.to_string());
                    if result.is_ok() {
                        let reply = match gooncave_core::subscription_tags(&library).await {
                            Ok(tags) => subscription_reply(&library, tags, None).await,
                            Err(e) => {
                                Reply::Notice(format!("Could not load subscription badges: {e}"))
                            }
                        };
                        if updates.send(reply).is_err() {
                            return;
                        }
                    }
                    if updates.send(Reply::Following(id, Box::new(result))).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::Accounts(id, job) => {
                let probe = job.probe();
                if let Some(task) = account_probe.take() {
                    task.abort();
                }
                let library = db.clone();
                let updates = responses.clone();
                let task = rt.spawn(async move {
                    let result = job.run(&library).await;
                    if updates.send(Reply::Accounts(id, Box::new(result))).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                if probe {
                    account_probe = Some(task);
                }
                continue;
            }
            Request::TrashPage(revision, offset) => {
                Reply::Page(revision, rt.block_on(super::trash::page(&db, offset)))
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            Request::ImportShared => {
                let library = db.clone();
                let updates = responses.clone();
                #[cfg(target_os = "android")]
                let inbox = data.join("Inbox");
                writes = rt.spawn(async move {
                    let ready = writes.await.map_err(|e| e.to_string());
                    #[cfg(target_os = "ios")]
                    let import = crate::ios_share::import(&library);
                    #[cfg(target_os = "android")]
                    let import = crate::ios_share::import_at(&library, &inbox);
                    let reply = Reply::SharedImported(match ready {
                        Ok(()) => import.await.and_then(|value| match value {
                            Some(value) => super::imports::report(value),
                            None => Ok((false, Vec::new())),
                        }),
                        Err(error) => Err(error),
                    });
                    if updates.send(reply).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            #[cfg(target_os = "ios")]
            Request::ImportPhotos => {
                let library = db.clone();
                let updates = responses.clone();
                writes = rt.spawn(async move {
                    let ready = writes.await.map_err(|e| e.to_string());
                    let reply = Reply::Imported(match ready {
                        Ok(()) => super::imports::photos(&library).await,
                        Err(error) => Err(error),
                    });
                    if updates.send(reply).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            job @ (Request::Batch(_)
            | Request::Import(_)
            | Request::ChangeTrash(_)
            | Request::ViewerDelete(_, _)) => {
                let library = db.clone();
                let updates = responses.clone();
                writes = rt.spawn(async move {
                    let ready = writes
                        .await
                        .map_err(|e| format!("Library preparation failed — {e}"));
                    let reply = match job {
                        Request::ChangeTrash(change) => Reply::TrashChanged(match ready {
                            Ok(()) => change.run(&library).await,
                            Err(e) => Err(e),
                        }),
                        Request::ViewerDelete(sha, change) => Reply::ViewerDeleted(
                            sha,
                            match ready {
                                Ok(()) => change.run(&library).await,
                                Err(e) => Err(e),
                            },
                        ),
                        Request::Batch(batch) => Reply::Edited(match ready {
                            Ok(()) => batch.run(&library).await,
                            Err(message) => (
                                super::imports::Notice::Retry(message, batch),
                                Default::default(),
                            ),
                        }),
                        Request::Import(paths) => Reply::Imported(match ready {
                            Ok(()) => super::imports::add(&library, paths).await,
                            Err(e) => Err(e),
                        }),
                        _ => unreachable!(),
                    };
                    if updates.send(reply).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            #[cfg(any(target_os = "android", target_os = "ios"))]
            Request::ShareOriginal(id) => {
                let library = db.clone();
                let updates = responses.clone();
                original_tasks.spawn(&rt, id.clone(), async move {
                    let result = super::sources::share_original(&library, id).await;
                    if updates.send(Reply::ShareFinished(result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            #[cfg(target_os = "ios")]
            Request::ShareSourceLink(url) => {
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = gooncave_core::native_share::send_web_link(&url)
                        .await
                        .map(|_| ())
                        .map_err(|error| error.to_string());
                    if updates.send(Reply::ShareFinished(result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::SaveSource(id, path) => {
                let library = db.clone();
                let updates = responses.clone();
                original_tasks.spawn(&rt, id.clone(), async move {
                    let result = super::sources::save(&library, id, path).await;
                    if updates.send(Reply::SourceSaved(result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::Sources(id, links, ahead, scan) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let report =
                        super::sources::load(&library, id.clone(), links, ahead, scan).await;
                    if updates
                        .send(Reply::Sources(id, scan, Box::new(report)))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::UpdateCheck => {
                check_update(&rt, &db, responses);
                continue;
            }
            Request::UpdateInstall => Reply::UpdateInstalled(
                gooncave_core::app_update::start_install().map_err(|error| error.to_string()),
            ),
            Request::UpdateDismiss(version) => {
                if let Err(error) =
                    rt.block_on(gooncave_core::app_update::dismiss_notice(&db, version))
                {
                    eprintln!("[developer] Could not dismiss the release notice: {error}");
                }
                continue;
            }
            Request::StopLibrarySync => {
                if let Some((shutdown, task)) = sync_task.take() {
                    let updates = responses.clone();
                    #[cfg(target_os = "linux")]
                    let pending = super::RESTART_AFTER_UPDATE
                        .load(std::sync::atomic::Ordering::Relaxed)
                        .then(|| std::mem::replace(&mut writes, rt.spawn(async {})));
                    rt.spawn(async move {
                        #[cfg(target_os = "linux")]
                        if let Some(pending) = pending {
                            if let Err(error) = pending.await {
                                eprintln!("[developer] A library write ended unexpectedly before the update restart: {error}");
                            }
                        }
                        let _ = shutdown.send(());
                        if let Err(error) = task.await {
                            eprintln!("[developer] Library sync stopped unexpectedly: {error}");
                        }
                        if updates.send(Reply::LibrarySyncStopped).is_ok() {
                            SignalToUI::set_ui_signal();
                        }
                    });
                    continue;
                }
                Reply::LibrarySyncStopped
            }
            Request::ReloadBackupPreferences => match rt.block_on(Preferences::load(&db)) {
                Ok(prefs) => {
                    blacklist = prefs.blacklist.clone();
                    Reply::Preferences(prefs)
                }
                Err(error) => Reply::Notice(format!(
                    "Backup imported, but settings could not reload. {error}"
                )),
            },
            Request::Shortcuts(token, job) => Reply::Shortcuts(token, rt.block_on(job.run(&db))),
            Request::IssueReport(token, job) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = job.run(&library).await;
                    if updates.send(Reply::IssueReport(token, result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::FileSources(token, job) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = job.run(&library).await;
                    if updates.send(Reply::FileSources(token, result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::DeviceSync(token, job) => {
                let library = db.clone();
                let updates = responses.clone();
                let changed = !matches!(job, super::settings::device_sync::Job::Read);
                rt.spawn(async move {
                    let result = job.run(&library).await;
                    if updates
                        .send(Reply::DeviceSync(token, result, changed))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::OriginalSettings(job) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = job.run(&library).await;
                    if updates.send(Reply::OriginalSettings(result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::Backup(job) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = job.run(&library).await;
                    if updates.send(Reply::Backup(result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::LibraryOpened(id, read_keep) => {
                if let Err(error) = rt.block_on(gooncave_core::mark_library_opened(&db, &id)) {
                    if responses
                        .send(Reply::Notice(format!(
                            "Could not record this file in History: {error}"
                        )))
                        .is_err()
                    {
                        break;
                    }
                    SignalToUI::set_ui_signal();
                }
                let Some(generation) = read_keep else {
                    continue;
                };
                Reply::FileKeep(
                    generation,
                    rt.block_on(gooncave_core::file_keep(&db, id))
                        .map_err(|e| e.to_string()),
                )
            }
            Request::SetKeep(id, sha, keep) => {
                let library = db.clone();
                let updates = responses.clone();
                original_tasks.spawn(&rt, id.clone(), async move {
                    let result = gooncave_core::set_file_keep(&library, id, keep)
                        .await
                        .map_err(|e| e.to_string());
                    if updates.send(Reply::Kept(sha, result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::ExploreRead(posts) => {
                match rt.block_on(gooncave_core::mark_explore_posts_read(&db, &posts)) {
                    Ok(_) => continue,
                    Err(error) => {
                        Reply::Notice(format!("Could not record posts in History: {error}"))
                    }
                }
            }
            Request::RemoveHistory(generation, keys) => {
                let mut removed = Vec::new();
                let mut error = None;
                for chunk in keys.chunks(gooncave_core::MAX_HISTORY_REMOVALS) {
                    match rt.block_on(gooncave_core::remove_explore_history(&db, chunk)) {
                        Ok(_) => removed.extend_from_slice(chunk),
                        Err(cause) => {
                            eprintln!("[developer] Could not remove entries from History: {cause}");
                            error = Some(cause.to_string());
                            break;
                        }
                    }
                }
                Reply::HistoryRemoved(generation, removed, error)
            }
            Request::SubscriptionCount(generation, sites, after, unread) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                Reply::SubscriptionCount(
                    generation,
                    rt.block_on(gooncave_core::explore_subscriptions_new(
                        &db,
                        Some(&sites),
                        after,
                        unread,
                    ))
                    .map_err(|e| e.to_string()),
                )
            }
            Request::ExploreSites(generation) => {
                explore_jobs.close();
                let library = db.clone();
                let updates = responses.clone();
                explore_jobs.sites = Some(rt.spawn(async move {
                    let result = async {
                        let sites = explore::sites(&library).await?;
                        let prefs = library
                            .call(|conn| gooncave_core::ExploreReadPreferences::load(conn))
                            .await?;
                        Ok::<_, gooncave_core::Error>((sites, prefs))
                    }
                    .await
                    .map_err(|error| error.to_string());
                    if updates
                        .send(Reply::ExploreSites(generation, result))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                }));
                continue;
            }
            Request::ExploreSearch(generation, mut stream) => {
                if explore_jobs.generation != Some(generation) {
                    explore_jobs.reset(Some(generation));
                } else if let Some(task) = explore_jobs.search.take() {
                    task.abort();
                }
                let library = db.clone();
                let updates = responses.clone();
                explore_jobs.search = Some(rt.spawn(async move {
                    let result = stream
                        .load(&library)
                        .await
                        .map_err(|error| error.to_string());
                    if updates
                        .send(Reply::ExplorePage(generation, stream, result))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                }));
                continue;
            }
            Request::ExploreGalleryFavorites(generation, revision, posts) => {
                if explore_jobs.generation == Some(generation) {
                    if let Some(task) = explore_jobs.gallery_matches.take() {
                        task.abort();
                    }
                    let library = db.clone();
                    let updates = responses.clone();
                    explore_jobs.gallery_matches = Some(rt.spawn(async move {
                        let result =
                            gooncave_core::explore_gallery_favorite_matches(&library, &posts)
                                .await
                                .map_err(|error| error.to_string());
                        if updates
                            .send(Reply::ExploreGalleryFavorites(generation, revision, result))
                            .is_ok()
                        {
                            SignalToUI::set_ui_signal();
                        }
                    }));
                }
                continue;
            }
            Request::ExploreThumb(generation, index, url, local) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                explore_jobs.thumbs.retain(|_, task| !task.is_finished());
                if explore_jobs.thumbs.contains_key(&index) {
                    continue;
                }
                // The UI can request a replacement as soon as it receives a reply.
                if explore_jobs.thumbs.len() >= 2 * EXPLORE_THUMB_LIMIT {
                    Reply::ExploreThumb(
                        generation,
                        index,
                        Err("Explore preview queue is full".into()),
                    )
                } else {
                    let library = db.clone();
                    let slots = preview_slots.clone();
                    let updates = responses.clone();
                    explore_jobs.thumbs.insert(
                        index,
                        rt.spawn(async move {
                            let result = if local {
                                tokio::task::spawn_blocking(move || {
                                    decode(&library.library().thumbnails, &url)
                                })
                                .await
                                .unwrap_or_else(|e| Err(e.to_string()))
                            } else {
                                load_explore_picture(false, &library, &url, slots).await
                            };
                            if updates
                                .send(Reply::ExploreThumb(generation, index, result))
                                .is_ok()
                            {
                                SignalToUI::set_ui_signal();
                            }
                        }),
                    );
                    continue;
                }
            }
            Request::CloseExploreDetail => {
                explore_jobs.close_detail();
                continue;
            }
            Request::ExploreRelations(generation, token, post) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                let library = db.clone();
                let updates = responses.clone();
                explore_jobs.metadata.spawn_on(
                    async move {
                        let result = gooncave_core::explore_post_relations(&library, &post)
                            .await
                            .map_err(|error| error.to_string());
                        if updates
                            .send(Reply::ExploreRelations(generation, token, result))
                            .is_ok()
                        {
                            SignalToUI::set_ui_signal();
                        }
                    },
                    rt.handle(),
                );
                continue;
            }
            Request::RelatedThumb(generation, token, index, url) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                let library = db.clone();
                let slots = preview_slots.clone();
                let updates = responses.clone();
                explore_jobs.metadata.spawn_on(
                    async move {
                        let result = load_explore_picture(false, &library, &url, slots).await;
                        if updates
                            .send(Reply::RelatedThumb(generation, token, index, result))
                            .is_ok()
                        {
                            SignalToUI::set_ui_signal();
                        }
                    },
                    rt.handle(),
                );
                continue;
            }
            Request::ExploreMetadata(generation, token, site, remote, tags, text) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                let library = db.clone();
                let updates = responses.clone();
                explore_jobs.metadata.spawn_on(
                    async move {
                        if tags {
                            let result = gooncave_core::explore_post_tags(&library, &site, &remote)
                                .await
                                .map_err(|error| error.to_string());
                            let includes_text =
                                result.as_ref().is_ok_and(|data| data.text.is_some());
                            if updates
                                .send(Reply::ExploreTags(generation, token, result))
                                .is_err()
                            {
                                return;
                            }
                            SignalToUI::set_ui_signal();
                            if includes_text {
                                return;
                            }
                        }
                        if text {
                            let load =
                                || gooncave_core::explore_post_text(&library, &site, &remote);
                            let result = match load().await {
                                Ok(data) => Ok(data),
                                Err(_) => {
                                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                                    load().await.map_err(|error| error.to_string())
                                }
                            };
                            if updates
                                .send(Reply::ExploreText(generation, token, result))
                                .is_ok()
                            {
                                SignalToUI::set_ui_signal();
                            }
                        }
                    },
                    rt.handle(),
                );
                continue;
            }
            Request::ExploreComments(generation, token, site, remote) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                if let Some(task) = explore_jobs.comments.take() {
                    task.abort();
                }
                let library = db.clone();
                let updates = responses.clone();
                explore_jobs.comments = Some(rt.spawn(async move {
                    let load = || gooncave_core::explore_post_comments(&library, &site, &remote);
                    let result = match load().await {
                        Ok(comments) => Ok(comments),
                        Err(_) => {
                            // The web query client retries a failed core response once.
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            load().await.map_err(|error| error.to_string())
                        }
                    };
                    if updates
                        .send(Reply::ExploreComments(generation, token, result))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                }));
                continue;
            }
            Request::ExploreDetailMedia(generation, token, url, kind) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                if let Some(task) = explore_jobs.detail.take() {
                    task.abort();
                }
                let library = db.clone();
                let slots = detail_slot.clone();
                let updates = responses.clone();
                explore_jobs.detail = Some(rt.spawn(async move {
                    let result = match kind {
                        MediaKind::Image => load_explore_picture(true, &library, &url, slots)
                            .await
                            .map(Media::Image),
                        MediaKind::Video => gooncave_core::explore_video(&library, &url)
                            .await
                            .map(Media::Video)
                            .map_err(|e| e.to_string()),
                    };
                    if updates
                        .send(Reply::ExploreDetailMedia(generation, token, result))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                }));
                continue;
            }
            Request::CloseExplore => {
                explore_jobs.close();
                continue;
            }
            Request::OpenHistoryFile(generation, token, id) => Reply::HistoryFile(
                generation,
                token,
                rt.block_on(super::explore::local_history::lookup(&db, id)),
            ),
            Request::OpenFolder => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn_blocking(move || {
                    if let Err(e) = super::imports::open_folder(&library) {
                        if updates.send(Reply::Notice(e)).is_ok() {
                            SignalToUI::set_ui_signal();
                        }
                    }
                });
                continue;
            }
            Request::ViewerStar(id) => {
                let outcome = rt.block_on(super::viewer_actions::vote(&db, id.clone()));
                Reply::ViewerStar(id, outcome)
            }
            Request::SubscribeSearch(search) => rt.block_on(async {
                match gooncave_core::subscribe_search(&db, &search).await {
                    Ok(tags) => {
                        subscription_reply(&db, tags, Some(format!("Subscribed to {search}"))).await
                    }
                    Err(error) => Reply::Notice(format!("Could not subscribe to search. {error}")),
                }
            }),
            Request::Subscribe(tag, artist, desired) => {
                match rt.block_on(gooncave_core::set_tag_subscription(
                    &db, &tag, artist, desired,
                )) {
                    Ok(tags) => {
                        let message = if desired {
                            format!("Subscribed to {tag}")
                        } else {
                            format!("Removed subscription to {tag}")
                        };
                        rt.block_on(subscription_reply(&db, tags, Some(message)))
                    }
                    Err(error) => Reply::Notice(format!("Could not update subscriptions. {error}")),
                }
            }
            Request::Blacklist(tag, add) => {
                match rt.block_on(crate::query::Blacklist::set(&db, tag.clone(), add)) {
                    Ok(list) => {
                        let changed = blacklist.gallery() != list.gallery();
                        blacklist = list;
                        let message = if add {
                            format!("Blacklisted {tag}")
                        } else {
                            format!("Removed {tag} from blacklist")
                        };
                        Reply::Blacklist(blacklist.tags.clone(), changed, Some(message))
                    }
                    Err(e) => Reply::Notice(e),
                }
            }
            Request::RefreshTags(generation, id) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = super::tags::refresh(&library, id).await;
                    if updates.send(Reply::TagChanged(generation, result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::RemoveTag(generation, id, name) => {
                Reply::TagChanged(generation, rt.block_on(super::tags::remove(&db, id, &name)))
            }
            Request::AddTag(generation, id, text, category) => {
                let result = rt
                    .block_on(gooncave_core::add_manual_tag(
                        &db,
                        id,
                        text.trim(),
                        &category,
                    ))
                    .map_err(|e| e.to_string())
                    .and_then(|found| found.then_some(()).ok_or_else(|| "File not found".into()));
                Reply::TagAdded(generation, text, result)
            }
            Request::Tags(generation, id) => {
                Reply::Tags(generation, rt.block_on(super::tags::load(&db, id)))
            }
            Request::Suggest(revision, term, vocabulary) => {
                Reply::Suggestions(revision, rt.block_on(suggest(&db, term, vocabulary)))
            }
            Request::Appearance(value) => {
                Reply::Appearance(value.save(&data).map(|()| value).map_err(|e| e.to_string()))
            }
            Request::Save(change) => Reply::Saved(rt.block_on(change.save(&db))),
            Request::Tagging(job) => Reply::Tagging(rt.block_on(job.run(&db))),
            Request::QualityProgress => Reply::QualityProgress(
                rt.block_on(gooncave_core::best_quality_progress(&db))
                    .map_err(|e| e.to_string())
                    .and_then(|value| serde_json::from_value(value).map_err(|e| e.to_string())),
            ),
            Request::MatchingImages(token, action) => {
                let library = db.clone();
                let updates = responses.clone();
                rt.spawn(async move {
                    let result = gooncave_core::matching_images_action(&library, action)
                        .await
                        .map_err(|error| error.to_string());
                    if updates.send(Reply::MatchingImages(token, result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::CacheUsage => Reply::CacheUsage(
                rt.block_on(db.call(|conn| gooncave_core::cache_usage_bytes(conn)))
                    .map_err(|e| e.to_string()),
            ),
            Request::Recent(term) => {
                match rt.block_on(
                    db.call(move |conn| gooncave_core::recent_searches(conn, term.as_deref())),
                ) {
                    Ok(list) => Reply::Recent(list),
                    Err(error) => {
                        Reply::Notice(format!("Could not update recent searches: {error}"))
                    }
                }
            }
            Request::SaveUnread(value) => {
                match rt.block_on(db.call(move |conn| {
                    gooncave_core::ExploreReadPreferences::save_unread(conn, value)
                })) {
                    Ok(()) => continue,
                    Err(error) => Reply::Notice(format!("Could not save unread filter: {error}")),
                }
            }
            Request::SaveOrder(order) => {
                match rt.block_on(
                    db.call(move |conn| {
                        gooncave_core::files::save_gallery_order(conn, order.key())
                    }),
                ) {
                    Ok(()) => continue,
                    Err(e) => Reply::Error(format!("Cannot save Library order: {e}")),
                }
            }
            Request::ReleaseOriginal(id) => {
                animation = None;
                let library = db.clone();
                original_tasks.spawn(&rt, id.clone(), async move {
                    if let Err(error) = gooncave_core::release_original(&library, &id).await {
                        eprintln!("[developer] Could not release an opened original: {error}");
                    }
                });
                continue;
            }
            Request::Advance(generation) => {
                let Some(stream) = animation.as_mut() else {
                    continue;
                };
                let frame = stream.advance();
                if !matches!(frame, Ok(Some(_))) {
                    animation = None;
                }
                Reply::Motion(generation, frame)
            }
            Request::ResolveOriginal(generation, id) => {
                let library = db.clone();
                let updates = responses.clone();
                original_tasks.spawn(&rt, id.clone(), async move {
                    let result = gooncave_core::files::open_original(&library, id)
                        .await
                        .map_err(|error| error.to_string())
                        .and_then(|path| {
                            path.ok_or_else(|| "The original is unavailable.".to_owned())
                        });
                    if updates
                        .send(Reply::OriginalPath(generation, result))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::Original(generation, path) => {
                animation = None;
                if matches!(
                    gooncave_core::media::detect_kind(&path),
                    Some(gooncave_core::media::MediaKind::Video)
                ) {
                    Reply::Video(generation, path)
                } else {
                    match Animation::open(&path) {
                        Ok(Some(mut stream)) => {
                            let frame = stream.advance();
                            if matches!(frame, Ok(Some(_))) {
                                animation = Some(stream);
                            }
                            Reply::Motion(generation, frame)
                        }
                        Ok(None) => Reply::Original(generation, decode_file(&path)),
                        Err(e) => Reply::Original(generation, Err(e)),
                    }
                }
            }
            Request::Page(revision, query, offset) => {
                let result = match query.filters() {
                    Some(filters) => {
                        let blocked =
                            crate::query::effective_blacklist(blacklist.gallery(), &query.tags)
                                .cloned()
                                .collect();
                        rt.block_on(page_with_blacklist(&db, filters, offset, blocked))
                    }
                    None => Ok(Page {
                        files: Vec::new(),
                        total: 0,
                    }),
                };
                Reply::Page(revision, result)
            }
            Request::Thumb(revision, index, name) => {
                Reply::Thumb(revision, index, decode(&db.library().thumbnails, &name))
            }
        };
        if responses.send(reply).is_err() {
            break;
        }
        SignalToUI::set_ui_signal();
    }
    if let Some((shutdown, task)) = sync_task {
        let _ = shutdown.send(());
        if let Err(error) = rt.block_on(task) {
            eprintln!("[developer] Library sync stopped unexpectedly: {error}");
        }
    }
    Ok(())
}

fn private_root(directory: Option<String>) -> Option<PathBuf> {
    directory
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join("native"))
}

impl Worker {
    pub fn next_reply(&self, revision: usize) -> Option<Reply> {
        self.recv.try_iter().find(|reply| match reply {
            Reply::Page(id, _) | Reply::Thumb(id, _, _) => *id == revision,
            _ => true,
        })
    }

    pub fn start(cx: &makepad_widgets::Cx) -> Self {
        let (send, requests) = channel();
        let (responses, recv) = channel();
        #[cfg(any(target_os = "ios", target_os = "android"))]
        send.send(Request::ImportShared)
            .expect("the new worker request channel has its receiver");
        let root = if cfg!(any(target_os = "android", target_os = "ios")) {
            private_root(cx.get_data_dir())
        } else {
            Some(
                std::env::args_os()
                    .nth(1)
                    .map(PathBuf::from)
                    .unwrap_or_else(|| PathBuf::from("storage/native")),
            )
        };
        #[cfg(target_os = "android")]
        let system_cache = cx.os_type().get_cache_dir().map(PathBuf::from);
        #[cfg(target_os = "ios")]
        let system_cache = crate::ios_cache::directory();
        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let system_cache = None;
        std::thread::spawn(move || {
            if let Err(e) = root
                .ok_or_else(|| String::from("Private storage unavailable"))
                .and_then(|root| run(root, system_cache, requests, &responses))
            {
                if responses.send(Reply::Error(e)).is_ok() {
                    SignalToUI::set_ui_signal();
                }
            }
        });
        Self { send, recv }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_worker_locks_each_library_until_it_closes() {
        let directory = tempfile::tempdir().unwrap();
        let library = directory.path().join("first");
        let lock = lock_library(&library).unwrap();
        assert!(lock_library(&library).unwrap_err().contains("already open"));
        let _other = lock_library(&directory.path().join("second")).unwrap();
        drop(lock);
        assert!(lock_library(&library).is_ok());
    }

    #[test]
    fn private_storage_never_falls_back_to_the_working_directory() {
        for dir in [None, Some(String::new()), Some("files".into())] {
            assert_eq!(private_root(dir), None);
        }
        let root = tempfile::tempdir().unwrap();
        assert_eq!(
            private_root(Some(root.path().to_string_lossy().into_owned())),
            Some(root.path().join("native"))
        );
    }
    use std::collections::HashMap;

    #[test]
    fn original_operations_serialize_by_file_without_blocking_other_files() {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let mut jobs = super::OriginalTasks::default();
        let (unblock, waiting) = tokio::sync::oneshot::channel::<()>();
        let (signal, mut events) = tokio::sync::mpsc::unbounded_channel();
        let done = signal.clone();
        jobs.spawn(&rt, "first".into(), async move {
            waiting.await.unwrap();
            done.send("opened").unwrap();
        });
        let done = signal.clone();
        jobs.spawn(&rt, "first".into(), async move {
            done.send("released").unwrap();
        });
        jobs.spawn(&rt, "second".into(), async move {
            signal.send("other").unwrap();
        });
        rt.block_on(async {
            tokio::time::timeout(std::time::Duration::from_secs(2), async {
                assert_eq!(events.recv().await, Some("other"));
                assert!(events.try_recv().is_err());
                unblock.send(()).unwrap();
                assert_eq!(events.recv().await, Some("opened"));
                assert_eq!(events.recv().await, Some("released"));
            })
            .await
            .unwrap();
        });
    }
    #[test]
    fn old_search_results_and_thumbnails_never_replace_the_new_list() {
        let (send, _requests) = channel();
        let (tx, recv) = channel();
        let worker = Worker { send, recv };
        tx.send(Reply::Page(1, Err("previous search".into())))
            .unwrap();
        tx.send(Reply::Thumb(1, 0, Err("old thumbnail".into())))
            .unwrap();
        tx.send(Reply::Preferences(Preferences {
            max_grid_columns: 3,
            video_skip_seconds: 15,
            ..Default::default()
        }))
        .unwrap();
        tx.send(Reply::Page(
            2,
            Ok(Page {
                files: vec![],
                total: 0,
            }),
        ))
        .unwrap();
        assert!(matches!(
            worker.next_reply(2),
            Some(Reply::Preferences(Preferences {
                max_grid_columns: 3,
                video_skip_seconds: 15,
                ..
            }))
        ));
        assert!(matches!(worker.next_reply(2), Some(Reply::Page(2, Ok(_)))));
        assert!(worker.next_reply(2).is_none());
    }
    #[test]
    fn explore_previews_limit_input_and_do_not_upscale() {
        let png = |width, height| {
            let mut bytes = Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(image::RgbImage::new(width, height))
                .write_to(&mut bytes, image::ImageFormat::Png)
                .unwrap();
            bytes.into_inner()
        };
        let small = explore_picture(png(12, 24), false).unwrap();
        assert_eq!((small.width, small.height), (12, 24));
        let full = explore_picture(png(1200, 600), true).unwrap();
        assert_eq!((full.width, full.height), (1200, 600));
        let large = explore_picture(png(1200, 600), false).unwrap();
        assert_eq!((large.width, large.height), (512, 256));
        assert!(explore_picture(png(4100, 1), false).is_err());
    }

    #[tokio::test]
    async fn resolves_the_original_by_id_and_detects_removal() {
        let root = tempfile::tempdir().unwrap();
        let db = Database::open(&root.path().join("data"), &root.path().join("library")).unwrap();
        let source = db.library().root.join("picture.png");
        image::RgbImage::new(32, 64).save(&source).unwrap();
        gooncave_core::library::scan(&db).await.unwrap();
        let first = crate::library::page(&db, HashMap::new(), 0)
            .await
            .unwrap()
            .files
            .remove(0);
        let path = gooncave_core::files::local_path(&db, first.id.clone())
            .await
            .unwrap()
            .unwrap();
        let pixels = decode_file(&path).unwrap();
        assert_eq!((pixels.width, pixels.height), (32, 64));
        std::fs::remove_file(source).unwrap();
        assert!(gooncave_core::files::local_path(&db, first.id)
            .await
            .unwrap()
            .is_none());
    }
}

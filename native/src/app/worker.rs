use super::animation::{Animation, Frame};
use super::explore::collection;
use super::explore::detail::{Media, MediaKind};
use crate::explore;
use crate::library::{page_with_blacklist, Page};
use crate::{
    completion::{suggest, Suggestion},
    query::{Order, Preferences, Query},
};
use gooncave_core::{db::Database, device_preferences::VideoSound, eprintln};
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
use tokio::{
    sync::Semaphore,
    task::{JoinHandle, JoinSet},
};

pub(super) const EXPLORE_THUMB_LIMIT: usize = 4;
pub(super) const OFFLINE_ORIGINAL: &str =
    "This file is not on this device. It opens when you reconnect.";

pub(super) enum LibraryRead {
    SourceText(String, bool),
    SiteInfo(String),
    Comments(String, bool),
    Pools(String, bool),
    Related(String, bool),
    Thumbnail(usize, String),
    Post(String, String, bool),
    File(usize, String),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum GridMotionSource {
    Library(String),
    Explore(String),
}

pub(super) enum GridMotionMedia {
    CachedVideo(PathBuf),
    TemporaryVideo(tempfile::TempPath),
    Gif { first: Frame, next: Sender<()> },
}

pub enum Request {
    SetupSources,
    SetupAccountTip(u64, super::setup_hint::Tip),
    DismissSetupHint(super::setup_hint::Tip),
    IssueReport(u64, super::settings::report::Job),
    Shortcuts(u64, super::settings::shortcuts::Job),
    FileSources(u64, super::settings::file_sources::Job),
    Backup(super::settings::backup::Job),
    ReloadBackupPreferences,
    SaveVideoSound(VideoSound),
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
    ImportClipboardImage(makepad_widgets::makepad_platform::clipboard_read::ClipboardImage),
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
    SearchPostLink(usize, String, bool),
    ExploreSites(usize),
    SubscriptionCount(usize, Vec<String>, i64, bool),
    SubscriptionProgress(usize),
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
    ExploreTileVideo(usize, u64, String),
    CancelExploreTileVideo(usize, u64),
    GridMotion(u64, GridMotionSource),
    CancelGridMotion(u64),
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
    Page(usize, Query, usize, bool),
    LibraryDuplicateGroups(usize),
    ResolveOriginal(OriginalTarget, String, bool),
    LibraryRead(usize, LibraryRead),
    Original(usize, std::path::PathBuf),
    Advance(usize),
    ReleaseOriginal(OriginalTarget, String),
    Thumb(usize, String),
}
pub enum Reply {
    SetupHints(super::setup_hint::Saved),
    SetupSources(Result<bool, String>),
    SetupAccountTip(u64, super::setup_hint::Tip, Result<bool, String>),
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
    AccountSites(Vec<crate::accounts::Site>),
    LibraryDuplicateGroups(
        usize,
        Result<Vec<crate::library_stacks::DuplicateGroup>, String>,
    ),
    Appearance(Result<crate::appearance::Appearance, String>),
    Saved(Result<super::settings::Change, String>),
    TrashChanged(Result<String, String>),
    TrashPurged,
    Edited(super::bulk::BatchResult),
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
    SearchPostLink(usize, Result<Option<Box<explore::Post>>, String>),
    SubscriptionCount(usize, Result<usize, String>),
    SubscriptionProgress(usize, gooncave_core::ExploreSubscriptionsProgress),
    ExploreSites(
        usize,
        Result<(Vec<explore::Site>, gooncave_core::ExploreReadPreferences), String>,
    ),
    ExplorePage(usize, Box<explore::Stream>, Result<explore::Load, String>),
    ExploreTotals(usize, Result<HashMap<String, Option<u64>>, String>),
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
    ExploreTileVideo(usize, u64, Result<tempfile::TempPath, String>),
    GridMotion(u64, Result<Option<GridMotionMedia>, String>),
    GridMotionFrame(u64, Result<Option<Frame>, String>),
    Blacklist(Vec<String>, bool, Option<String>),
    Subscriptions(HashSet<String>, HashSet<String>, Option<String>),
    ViewerStar(String, Result<super::viewer_actions::Vote, String>),
    ViewerDeleted(String, Result<String, String>),
    Indexed,
    ScanDone(bool),
    Preferences(Preferences),
    VideoSound(VideoSound),
    TagChanged(usize, Result<super::tags::Panel, String>),
    TagAdded(usize, String, Result<(), String>),
    Tags(usize, Result<super::tags::Panel, String>),
    Suggestions(usize, Result<Vec<Suggestion>, String>),
    Page(usize, Result<Page, String>),
    Video(usize, PathBuf),
    OriginalPath(OriginalTarget, String, Result<std::path::PathBuf, String>),
    SourceText(
        usize,
        bool,
        Result<Vec<gooncave_core::files::FileSourceText>, String>,
    ),
    LibraryComments(
        usize,
        bool,
        Result<gooncave_core::files::FileComments, String>,
    ),
    LibrarySiteInfo(
        usize,
        Result<Option<gooncave_core::files::FileSiteInfo>, String>,
    ),
    LibraryPools(
        usize,
        Result<Vec<gooncave_core::ExplorePoolNavigator>, String>,
    ),
    LibraryRelated(
        usize,
        Result<Vec<gooncave_core::ExploreRelatedPost>, String>,
    ),
    LibraryRelatedThumb(usize, usize, Result<ImageBuffer, String>),
    LibraryPost(usize, Result<Box<explore::Post>, String>),
    LibraryAsideFile(usize, usize, Result<crate::library::File, String>),
    Original(usize, Result<ImageBuffer, String>),
    Motion(usize, Result<Option<Frame>, String>),
    Thumb(usize, String, Result<ImageBuffer, String>),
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

async fn load_grid_motion(
    db: &Database,
    source: GridMotionSource,
) -> Result<Option<(PathBuf, Option<tempfile::TempPath>)>, String> {
    let online = super::network::online();
    match source {
        GridMotionSource::Library(name) => {
            gooncave_core::files::thumbnail_motion(db, &name, online)
                .await
                .map(|path| path.map(|path| (path, None)))
                .map_err(|error| error.to_string())
        }
        GridMotionSource::Explore(link) if online => gooncave_core::explore_motion(db, &link)
            .await
            .map(|path| Some((path.to_path_buf(), Some(path))))
            .map_err(|error| error.to_string()),
        GridMotionSource::Explore(_) => Ok(None),
    }
}

fn grid_motion_reply(updates: &Sender<Reply>, reply: Reply) -> bool {
    if updates.send(reply).is_err() {
        return false;
    }
    SignalToUI::set_ui_signal();
    true
}

fn play_grid_gif(
    token: u64,
    path: &Path,
    _temporary: Option<tempfile::TempPath>,
    updates: &Sender<Reply>,
) {
    let start = || {
        let mut animation = Animation::open(path)?.ok_or("Expected an animated thumbnail")?;
        let first = animation
            .advance()?
            .ok_or("Animated thumbnail has no frames")?;
        Ok::<_, String>((animation, first))
    };
    let (mut animation, first) = match start() {
        Ok(result) => result,
        Err(error) => {
            grid_motion_reply(updates, Reply::GridMotion(token, Err(error)));
            return;
        }
    };
    let (next, requests) = channel();
    if !grid_motion_reply(
        updates,
        Reply::GridMotion(token, Ok(Some(GridMotionMedia::Gif { first, next }))),
    ) {
        return;
    }
    for () in requests {
        let result = animation.advance();
        let ended = !matches!(&result, Ok(Some(_)));
        if !grid_motion_reply(updates, Reply::GridMotionFrame(token, result)) || ended {
            break;
        }
    }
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
    let bytes = if super::network::online() {
        explore::image(db, url).await
    } else {
        gooncave_core::explore_saved_image(db, url).await
    }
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
    totals: Option<JoinHandle<()>>,
    gallery_matches: Option<JoinHandle<()>>,
    detail: Option<JoinHandle<()>>,
    metadata: tokio::task::JoinSet<()>,
    pool: tokio::task::JoinSet<()>,
    comments: Option<JoinHandle<()>>,
    thumbs: HashMap<usize, JoinHandle<()>>,
    tile_videos: HashMap<u64, JoinHandle<()>>,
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
        if let Some(task) = self.totals.take() {
            task.abort();
        }
        for (_, task) in self.thumbs.drain() {
            task.abort();
        }
        for (_, task) in self.tile_videos.drain() {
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OriginalTarget {
    Viewer(usize),
    Tile(u64),
}

#[derive(Default)]
struct OriginalOwners {
    viewer: Option<usize>,
    tile: Option<u64>,
}

#[derive(Default)]
struct OriginalTasks {
    tasks: HashMap<String, JoinHandle<()>>,
    owners: HashMap<String, OriginalOwners>,
}

impl OriginalTasks {
    fn retain(&mut self, id: &str, target: OriginalTarget) {
        let owner = self.owners.entry(id.to_owned()).or_default();
        match target {
            OriginalTarget::Viewer(generation) => owner.viewer = Some(generation),
            OriginalTarget::Tile(generation) => owner.tile = Some(generation),
        }
    }

    fn release(&mut self, id: &str, target: OriginalTarget) -> bool {
        let Some(owner) = self.owners.get_mut(id) else {
            return matches!(target, OriginalTarget::Viewer(_));
        };
        match target {
            OriginalTarget::Viewer(generation) if owner.viewer == Some(generation) => {
                owner.viewer = None
            }
            OriginalTarget::Tile(generation) if owner.tile == Some(generation) => owner.tile = None,
            _ => return false,
        }
        // The core can remove an on-demand download when the last view closes.
        if owner.viewer.is_none() && owner.tile.is_none() {
            self.owners.remove(id);
            return true;
        }
        false
    }

    fn spawn(
        &mut self,
        rt: &tokio::runtime::Runtime,
        id: String,
        work: impl std::future::Future<Output = ()> + Send + 'static,
    ) {
        self.tasks.retain(|_, task| !task.is_finished());
        let previous = self.tasks.remove(&id);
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
        self.tasks.insert(id, next);
    }
}

async fn finish_library_sync(
    writes: JoinHandle<()>,
    common: Option<gooncave_core::background::CommonWorkers>,
    shutdown: tokio::sync::oneshot::Sender<()>,
    task: JoinHandle<()>,
) {
    if let Err(error) = writes.await {
        eprintln!("[developer] A library write ended unexpectedly during shutdown: {error}");
    }
    if let Some(common) = common {
        common.shutdown().await;
    }
    let _ = shutdown.send(());
    if let Err(error) = task.await {
        eprintln!("[developer] Library sync stopped unexpectedly: {error}");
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

pub(super) fn open_database(
    root: &std::path::Path,
    system_cache: Option<PathBuf>,
) -> Result<Database, String> {
    let data = root.join("data");
    #[cfg(target_os = "linux")]
    let data = linux_database_directory(root, data)?;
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
    Ok(db)
}

#[cfg(target_os = "linux")]
fn linux_database_directory(root: &std::path::Path, native: PathBuf) -> Result<PathBuf, String> {
    let database_exists = |directory: &std::path::Path| {
        let path = directory.join("library.sqlite");
        match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => Ok(true),
            Ok(_) => Err(format!(
                "{} is not a library database file.",
                path.display()
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
            Err(error) => Err(format!("Cannot inspect {}: {error}", path.display())),
        }
    };
    match (database_exists(root)?, database_exists(&native)?) {
        (true, false) => Ok(root.into()),
        (true, true) => Err(format!(
            "Two library databases were found in {}. Open a directory with a single library database.",
            root.display()
        )),
        (false, _) => Ok(native),
    }
}

fn run(
    root: PathBuf,
    system_cache: Option<PathBuf>,
    requests: Receiver<Request>,
    responses: &Sender<Reply>,
) -> Result<(), String> {
    #[cfg(not(target_os = "android"))]
    let _library_lock = gooncave_core::library::lock_library(&root)?;
    #[cfg(target_os = "ios")]
    {
        gooncave_core::decoder::register(Box::new(crate::media::Native));
        crate::ios_browser::start();
    }
    #[cfg(target_os = "android")]
    let library = {
        super::android_runtime::initialize_activity()?;
        super::android_background::library(&root, system_cache)?
    };
    #[cfg(target_os = "linux")]
    crate::browser::register(root.join("data").join("browser"));
    let rt = tokio::runtime::Runtime::new().map_err(|e| e.to_string())?;
    let _guard = rt.enter();
    #[cfg(target_os = "android")]
    let db = library.db.clone();
    #[cfg(not(target_os = "android"))]
    let db = open_database(&root, system_cache)?;
    #[cfg(target_os = "ios")]
    {
        crate::ios_background::attach(&db);
        crate::transfers::attach(&db);
    }
    let mut animation: Option<Animation> = None;
    let mut original_tasks = OriginalTasks::default();
    let mut library_metadata = JoinSet::new();
    let data = root.join("data");
    match rt.block_on(gooncave_core::device_preferences::inherit(&db)) {
        Ok(Some(transition)) => {
            if let Err(error) = super::device_transition::inherit(&data, &transition) {
                eprintln!("[developer] Could not restore device display preferences: {error}");
            }
        }
        Ok(None) => {}
        Err(error) => {
            eprintln!("[developer] Could not read the previous device preferences: {error}")
        }
    }
    if responses
        .send(Reply::Appearance(
            crate::appearance::Appearance::load(&data).map_err(|e| e.to_string()),
        ))
        .is_err()
    {
        return Ok(());
    }
    let mut setup_hints = super::setup_hint::Saved::load(&data).unwrap_or_else(|error| {
        eprintln!("[developer] Could not load setup suggestions: {error}");
        super::setup_hint::Saved::session()
    });
    if responses
        .send(Reply::SetupHints(setup_hints.clone()))
        .is_err()
    {
        return Ok(());
    }
    let video_sound = rt
        .block_on(db.call(|connection| VideoSound::load(connection)))
        .unwrap_or_else(|error| {
            eprintln!("[developer] Could not load video sound: {error}");
            VideoSound::default()
        });
    if responses.send(Reply::VideoSound(video_sound)).is_err() {
        return Ok(());
    }
    let preferences = rt.block_on(Preferences::load(&db))?;
    let mut blacklist = preferences.blacklist.clone();
    let has_sites = preferences.has_sites;
    if responses.send(Reply::Preferences(preferences)).is_err() {
        return Ok(());
    }
    if has_sites {
        match rt.block_on(crate::accounts::list(&db)) {
            Ok(sites) => {
                if responses.send(Reply::AccountSites(sites)).is_err() {
                    return Ok(());
                }
            }
            Err(error) => {
                eprintln!("[developer] Could not load Library source sites: {error}");
            }
        }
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
    #[cfg(target_os = "android")]
    rt.spawn(gooncave_core::run_android_favorites_sync(db.clone()));
    #[cfg(not(target_os = "android"))]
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
    let mut common = Some(gooncave_core::background::CommonWorkers::start(db.clone()));
    let (sync_shutdown, sync_close) = tokio::sync::oneshot::channel();
    let mut sync_task = Some((
        sync_shutdown,
        rt.spawn(gooncave_core::watch_library_sync(db.clone(), sync_close)),
    ));
    let mut explore_jobs = ExploreJobs::default();
    let mut search_post_link: Option<tokio::task::JoinHandle<()>> = None;
    let detail_slot = Arc::new(Semaphore::new(1));
    let tile_video_slots = Arc::new(Semaphore::new(2));
    let grid_motion_slots = Arc::new(Semaphore::new(2));
    let mut grid_motion_jobs: HashMap<u64, JoinHandle<()>> = HashMap::new();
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
        while let Some(joined) = library_metadata.try_join_next() {
            if joined.is_err_and(|error| error.is_panic()) {
                eprintln!("[developer] A Library detail task stopped unexpectedly");
            }
        }
        let reply = match request {
            Request::GridMotion(token, source) => {
                grid_motion_jobs.retain(|_, task| !task.is_finished());
                let db = db.clone();
                let slots = grid_motion_slots.clone();
                let updates = responses.clone();
                let task = rt.spawn(async move {
                    let result = {
                        let Ok(_permit) = slots.acquire().await else {
                            return;
                        };
                        load_grid_motion(&db, source).await
                    };
                    let media = match result {
                        Ok(Some((path, temporary)))
                            if path.extension().is_some_and(|ext| ext == "gif") =>
                        {
                            if let Err(error) = tokio::task::spawn_blocking(move || {
                                play_grid_gif(token, &path, temporary, &updates);
                            })
                            .await
                            {
                                eprintln!(
                                    "[developer] Thumbnail decoder stopped unexpectedly: {error}"
                                );
                            }
                            return;
                        }
                        Ok(Some((path, temporary))) => Ok(Some(temporary.map_or(
                            GridMotionMedia::CachedVideo(path),
                            GridMotionMedia::TemporaryVideo,
                        ))),
                        Ok(None) => Ok(None),
                        Err(error) => Err(error),
                    };
                    grid_motion_reply(&updates, Reply::GridMotion(token, media));
                });
                if let Some(previous) = grid_motion_jobs.insert(token, task) {
                    previous.abort();
                }
                continue;
            }
            Request::CancelGridMotion(token) => {
                if let Some(task) = grid_motion_jobs.remove(&token) {
                    task.abort();
                }
                continue;
            }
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
                    let result = read.run(&library, slots, !super::network::online()).await;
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
            | Request::ImportClipboardImage(_)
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
                            Err(message) => super::bulk::BatchResult {
                                notice: super::imports::Notice::Retry(message, batch),
                                votes: Default::default(),
                                deleted: Default::default(),
                            },
                        }),
                        Request::Import(paths) => Reply::Imported(match ready {
                            Ok(()) => super::imports::add(&library, paths).await,
                            Err(e) => Err(e),
                        }),
                        Request::ImportClipboardImage(image) => Reply::Imported(match ready {
                            Ok(()) => super::imports::add_clipboard_image(&library, image).await,
                            Err(error) => Err(error),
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
                    let common = common.take();
                    let pending = std::mem::replace(&mut writes, rt.spawn(async {}));
                    rt.spawn(async move {
                        finish_library_sync(pending, common, shutdown, task).await;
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
            Request::SetupSources => {
                let db = db.clone();
                let responses = responses.clone();
                rt.spawn(async move {
                    let result = gooncave_core::automatic_file_sources(&db)
                        .await
                        .map_err(|error| error.to_string());
                    if responses.send(Reply::SetupSources(result)).is_ok() {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::SetupAccountTip(token, tip) => {
                let db = db.clone();
                let responses = responses.clone();
                rt.spawn(async move {
                    use super::setup_hint::Tip;
                    let result = match tip {
                        Tip::Backup => {
                            gooncave_core::read_sync_settings(&db)
                                .await
                                .map(|settings| {
                                    settings["url"].as_str().is_none_or(str::is_empty)
                                        && settings["googleAccount"]
                                            .as_str()
                                            .is_none_or(str::is_empty)
                                })
                        }
                        Tip::Matching => gooncave_core::matching_images(&db)
                            .await
                            .map(|settings| settings.choice == gooncave_core::MatchingChoice::Off),
                        _ => Ok(false),
                    };
                    if responses
                        .send(Reply::SetupAccountTip(
                            token,
                            tip,
                            result.map_err(|error| error.to_string()),
                        ))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                });
                continue;
            }
            Request::DismissSetupHint(tip) => {
                if let Err(error) = setup_hints.dismiss(tip, &data) {
                    eprintln!("[developer] Could not save the setup suggestion dismissal: {error}");
                }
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
            Request::SubscriptionProgress(generation) => Reply::SubscriptionProgress(
                generation,
                gooncave_core::explore_subscriptions_progress(&db),
            ),
            Request::SearchPostLink(revision, text, offline) => {
                if let Some(task) = search_post_link.take() {
                    task.abort();
                }
                let library = db.clone();
                let updates = responses.clone();
                search_post_link = Some(rt.spawn(async move {
                    let result = async {
                        let sites = explore::sites(&library).await.map_err(|e| e.to_string())?;
                        let Some((site, id)) =
                            gooncave_core::post_link::post_link_target(&text, &sites)
                        else {
                            return Ok(None);
                        };
                        collection::read_post(&library, &site, &id, offline)
                            .await
                            .map(Some)
                    }
                    .await;
                    if updates
                        .send(Reply::SearchPostLink(revision, result))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                }));
                continue;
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
                    if let Some(query) = stream.count_query() {
                        let library = db.clone();
                        let updates = responses.clone();
                        explore_jobs.totals = Some(rt.spawn(async move {
                            let result = gooncave_core::explore_totals(
                                &library,
                                &query,
                                !super::network::online(),
                            )
                            .await
                            .map_err(|error| error.to_string());
                            if updates
                                .send(Reply::ExploreTotals(generation, result))
                                .is_ok()
                            {
                                SignalToUI::set_ui_signal();
                            }
                        }));
                    }
                } else if let Some(task) = explore_jobs.search.take() {
                    task.abort();
                }
                let library = db.clone();
                let updates = responses.clone();
                explore_jobs.search = Some(rt.spawn(async move {
                    let result = stream
                        .load(&library, !super::network::online())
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
                        let result = if super::network::online() {
                            gooncave_core::explore_post_relations(&library, &post).await
                        } else {
                            gooncave_core::explore_post_relations_saved(&library, &post).await
                        }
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
                        let online = super::network::online();
                        if tags {
                            let result = if online {
                                gooncave_core::explore_post_tags(&library, &site, &remote).await
                            } else {
                                gooncave_core::explore_post_tags_saved(&library, &site, &remote)
                                    .await
                            }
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
                            let load = || async {
                                if online {
                                    gooncave_core::explore_post_text(&library, &site, &remote).await
                                } else {
                                    gooncave_core::explore_post_text_saved(&library, &site, &remote)
                                        .await
                                }
                            };
                            let result = match load().await {
                                Err(_) if online => {
                                    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                                    load().await.map_err(|error| error.to_string())
                                }
                                result => result.map_err(|error| error.to_string()),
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
                    let online = super::network::online();
                    let load = || async {
                        if online {
                            gooncave_core::explore_post_comments(&library, &site, &remote).await
                        } else {
                            gooncave_core::explore_post_comments_saved(&library, &site, &remote)
                                .await
                        }
                    };
                    let result = match load().await {
                        Err(_) if online => {
                            // The web query client retries a failed core response once.
                            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                            load().await.map_err(|error| error.to_string())
                        }
                        result => result.map_err(|error| error.to_string()),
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
                        MediaKind::Video => if super::network::online() {
                            gooncave_core::explore_video(&library, &url).await
                        } else {
                            gooncave_core::explore_saved_video(&library, &url).await
                        }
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
            Request::ExploreTileVideo(generation, token, url) => {
                if explore_jobs.generation != Some(generation) {
                    continue;
                }
                explore_jobs
                    .tile_videos
                    .retain(|_, task| !task.is_finished());
                let library = db.clone();
                let slots = tile_video_slots.clone();
                let updates = responses.clone();
                let task = rt.spawn(async move {
                    let Ok(_permit) = slots.acquire().await else {
                        return;
                    };
                    let result = if super::network::online() {
                        gooncave_core::explore_video(&library, &url).await
                    } else {
                        Err(gooncave_core::Error::Remote("No connection.".into()))
                    };
                    if updates
                        .send(Reply::ExploreTileVideo(
                            generation,
                            token,
                            result.map_err(|error| error.to_string()),
                        ))
                        .is_ok()
                    {
                        SignalToUI::set_ui_signal();
                    }
                });
                explore_jobs.tile_videos.insert(token, task);
                continue;
            }
            Request::CancelExploreTileVideo(generation, token) => {
                if explore_jobs.generation == Some(generation) {
                    if let Some(task) = explore_jobs.tile_videos.remove(&token) {
                        task.abort();
                    }
                }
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
            Request::SaveVideoSound(sound) => {
                match rt.block_on(db.call(move |connection| sound.save(connection))) {
                    Ok(()) => continue,
                    Err(error) => Reply::Notice(format!("Could not save video sound: {error}")),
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
            Request::ReleaseOriginal(target, id) => {
                if matches!(target, OriginalTarget::Viewer(_)) {
                    animation = None;
                    library_metadata.abort_all();
                }
                if !original_tasks.release(&id, target) {
                    continue;
                }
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
            Request::LibraryRead(generation, read) => {
                let library = db.clone();
                let updates = responses.clone();
                let slots = preview_slots.clone();
                library_metadata.spawn_on(
                    async move {
                        let reply = match read {
                            LibraryRead::SourceText(id, offline) => {
                                let result = if offline {
                                    gooncave_core::files::saved_source_text(&library, id).await
                                } else {
                                    gooncave_core::files::load_source_text(&library, id).await
                                }
                                .map(Option::unwrap_or_default)
                                .map_err(|error| error.to_string());
                                Reply::SourceText(generation, offline, result)
                            }
                            LibraryRead::Comments(id, offline) => {
                                let result =
                                    gooncave_core::files::load_file_comments(&library, id, offline)
                                        .await
                                        .map(Option::unwrap_or_default)
                                        .map_err(|error| error.to_string());
                                Reply::LibraryComments(generation, offline, result)
                            }
                            LibraryRead::SiteInfo(id) => Reply::LibrarySiteInfo(
                                generation,
                                gooncave_core::files::load_file_site_info(&library, id)
                                    .await
                                    .map_err(|error| error.to_string()),
                            ),
                            LibraryRead::Pools(id, offline) => Reply::LibraryPools(
                                generation,
                                gooncave_core::files::load_file_pools(&library, id, offline)
                                    .await
                                    .map_err(|error| error.to_string()),
                            ),
                            LibraryRead::Related(id, offline) => Reply::LibraryRelated(
                                generation,
                                gooncave_core::files::load_file_relations(&library, id, offline)
                                    .await
                                    .map_err(|error| error.to_string()),
                            ),
                            LibraryRead::Thumbnail(index, url) => Reply::LibraryRelatedThumb(
                                generation,
                                index,
                                load_explore_picture(false, &library, &url, slots).await,
                            ),
                            LibraryRead::Post(site, id, offline) => {
                                let result = if offline {
                                    gooncave_core::explore_saved_post(&library, &site, &id)
                                        .await
                                        .and_then(|post| {
                                            post.ok_or_else(|| {
                                                gooncave_core::Error::Gone(
                                                    OFFLINE_ORIGINAL.to_owned(),
                                                )
                                            })
                                        })
                                } else {
                                    gooncave_core::explore_post(&library, &site, &id).await
                                }
                                .map(Box::new)
                                .map_err(|error| error.to_string());
                                Reply::LibraryPost(generation, result)
                            }
                            LibraryRead::File(token, id) => Reply::LibraryAsideFile(
                                generation,
                                token,
                                super::explore::local_history::lookup(&library, id).await,
                            ),
                        };
                        if updates.send(reply).is_ok() {
                            SignalToUI::set_ui_signal();
                        }
                    },
                    rt.handle(),
                );
                continue;
            }
            Request::ResolveOriginal(target, id, offline) => {
                let library = db.clone();
                let updates = responses.clone();
                original_tasks.retain(&id, target);
                original_tasks.spawn(&rt, id.clone(), async move {
                    let result = if offline {
                        gooncave_core::files::local_path(&library, id.clone()).await
                    } else {
                        gooncave_core::files::open_original(&library, id.clone()).await
                    }
                    .map_err(|error| error.to_string())
                    .and_then(|path| {
                        path.ok_or_else(|| {
                            if offline {
                                OFFLINE_ORIGINAL.to_owned()
                            } else {
                                "The original is unavailable.".to_owned()
                            }
                        })
                    });
                    if updates
                        .send(Reply::OriginalPath(target, id, result))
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
            Request::Page(revision, query, offset, offline) => {
                let result = match query.filters(offline) {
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
            Request::LibraryDuplicateGroups(revision) => {
                let result = rt.block_on(library_duplicate_groups(&db));
                Reply::LibraryDuplicateGroups(revision, result)
            }
            Request::Thumb(revision, name) => {
                let result = decode(&db.library().thumbnails, &name);
                Reply::Thumb(revision, name, result)
            }
        };
        if responses.send(reply).is_err() {
            break;
        }
        SignalToUI::set_ui_signal();
    }
    if let Err(error) = rt.block_on(writes) {
        eprintln!("[developer] A library write ended unexpectedly during shutdown: {error}");
    }
    if let Some(common) = common {
        rt.block_on(common.shutdown());
    }
    if let Some((shutdown, task)) = sync_task {
        let _ = shutdown.send(());
        if let Err(error) = rt.block_on(task) {
            eprintln!("[developer] Library sync stopped unexpectedly: {error}");
        }
    }
    Ok(())
}

async fn library_duplicate_groups(
    db: &Database,
) -> Result<Vec<crate::library_stacks::DuplicateGroup>, String> {
    const MAX_COMPARISONS: u64 = 100_000;
    let status = gooncave_core::duplicate_scan_status(db)
        .await
        .map_err(|error| error.to_string())?;
    let stale = status["stale"].as_bool().unwrap_or(false);
    if status["status"] != "running" && (status["status"] != "done" || stale) {
        gooncave_core::start_duplicate_scan(
            db,
            serde_json::json!({
                "intent":"automatic", "mediaType":"ALL", "maxComparisons":MAX_COMPARISONS
            }),
        )
        .await
        .map_err(|error| error.to_string())?;
    }
    if status["result"]["stats"]["comparisons"]
        .as_u64()
        .unwrap_or(0)
        >= MAX_COMPARISONS
    {
        eprintln!(
            "[developer] Duplicate comparison limit reached. Some copies may remain separate."
        );
    }
    match status["result"].get("groups") {
        Some(groups) => serde_json::from_value(groups.clone()).map_err(|error| error.to_string()),
        None => Ok(Vec::new()),
    }
}

pub(super) fn private_root(directory: Option<String>) -> Option<PathBuf> {
    directory
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .map(|path| path.join("native"))
}

impl Worker {
    pub fn next_reply(&self, revision: usize) -> Option<Reply> {
        self.recv.try_iter().find(|reply| match reply {
            Reply::Page(id, _) | Reply::Thumb(id, _, _) => *id == revision,
            Reply::LibraryDuplicateGroups(id, _) => *id == revision,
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

    #[tokio::test]
    async fn ordinary_quit_waits_for_queued_library_writes_before_stopping_sync() {
        let (release, blocked) = tokio::sync::oneshot::channel();
        let writes = tokio::spawn(async move { blocked.await.unwrap() });
        let (shutdown, mut stopped) = tokio::sync::oneshot::channel();
        let task = tokio::spawn(async {});
        let finishing = finish_library_sync(writes, None, shutdown, task);
        tokio::pin!(finishing);
        let mut context = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(std::future::Future::poll(finishing.as_mut(), &mut context).is_pending());
        assert!(matches!(
            stopped.try_recv(),
            Err(tokio::sync::oneshot::error::TryRecvError::Empty)
        ));
        release.send(()).unwrap();
        finishing.await;
        assert!(stopped.try_recv().is_ok());
    }

    #[test]
    fn grid_gif_decodes_on_demand_and_stops_when_the_tile_releases_it() {
        use image::{codecs::gif::GifEncoder, Rgba, RgbaImage};
        use std::time::Duration;

        let fixture = tempfile::tempdir().unwrap();
        let path = fixture.path().join("preview.gif");
        {
            let mut gif = GifEncoder::new(std::fs::File::create(&path).unwrap());
            for red in [64, 224] {
                gif.encode_frame(image::Frame::new(RgbaImage::from_pixel(
                    2,
                    2,
                    Rgba([red, 0, 0, 255]),
                )))
                .unwrap();
            }
        }
        let (updates, replies) = channel();
        let task = std::thread::spawn(move || play_grid_gif(1, &path, None, &updates));
        let Reply::GridMotion(1, Ok(Some(GridMotionMedia::Gif { first, next }))) =
            replies.recv_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("The thumbnail must supply its first frame and a request channel");
        };
        assert!(replies.try_recv().is_err());
        next.send(()).unwrap();
        let Reply::GridMotionFrame(1, Ok(Some(second))) =
            replies.recv_timeout(Duration::from_secs(2)).unwrap()
        else {
            panic!("A frame request must supply the next frame");
        };
        assert_ne!(first.pixels.data, second.pixels.data);
        drop(next);
        task.join().unwrap();
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn opens_existing_desktop_database_without_creating_a_second_library() {
        let profile = tempfile::tempdir().unwrap();
        let root = profile.path();
        let desktop = Database::open(root, &root.join("library")).unwrap();
        desktop
            .call(|conn| {
                conn.execute(
                    "INSERT INTO user_settings VALUES (?1, 'profile.fixture', 'true')",
                    [gooncave_core::db::OWNER_ID],
                )?;
                Ok(())
            })
            .await
            .unwrap();
        drop(desktop);
        let native = open_database(root, None).unwrap();
        let marker = native
            .call(|conn| {
                Ok(conn.query_row(
                    "SELECT value FROM user_settings WHERE user_id = ?1 AND key = 'profile.fixture'",
                    [gooncave_core::db::OWNER_ID],
                    |row| row.get::<_, String>(0),
                )?)
            })
            .await
            .unwrap();
        assert_eq!(marker, "true");
        assert_eq!(native.library().thumbnails, root.join("thumbnails"));
        assert!(!root.join("data/library.sqlite").exists());
        drop(native);
        std::fs::create_dir(root.join("data")).unwrap();
        std::fs::write(root.join("data/library.sqlite"), []).unwrap();
        assert!(open_database(root, None)
            .err()
            .unwrap()
            .contains("Two library databases"));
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
    fn an_original_is_released_only_after_both_views_finish() {
        let mut jobs = OriginalTasks::default();
        let viewer = OriginalTarget::Viewer(1);
        let old_tile = OriginalTarget::Tile(2);
        let new_tile = OriginalTarget::Tile(3);
        jobs.retain("same-file", viewer);
        jobs.retain("same-file", old_tile);
        jobs.retain("same-file", new_tile);
        jobs.retain("other-file", old_tile);

        assert!(!jobs.release("same-file", old_tile));
        assert!(jobs.release("other-file", old_tile));
        assert!(!jobs.release("same-file", viewer));
        assert!(jobs.release("same-file", new_tile));
        assert!(!jobs.release("same-file", new_tile));
    }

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
        tx.send(Reply::Thumb(
            1,
            "old.jpg".into(),
            Err("old thumbnail".into()),
        ))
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

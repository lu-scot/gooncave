/// Prints to stderr and adds the line to the app log, unless logs are off. Being declared first,
/// it replaces the standard `eprintln!` in every module of this crate; the desktop and iPhone
/// shells import it.
#[macro_export]
macro_rules! eprintln {
    ($($argument:tt)*) => {
        $crate::app_log::print(&format!($($argument)*))
    };
}

pub mod app_log;
pub mod app_update;
mod auto_favorite;
pub mod background;
mod backup;
mod best_quality;
#[cfg(all(target_os = "linux", feature = "flatpak-update"))]
pub mod flatpak_update;
pub use best_quality::{progress as best_quality_progress, watch as watch_best_quality};
pub use favorite_links::note_activity;
mod booru_engines;
mod booru_favorites;
mod booru_http;
mod booru_votes;
pub use booru_votes::{vote_explore_post, vote_explore_post_at};
mod boorus;
pub use boorus::{
    account_catalog, account_create, account_detect, account_removal, account_remove,
    account_sign_in, account_sites, account_test, account_update, AccountDetection, AccountRemoval,
    AccountWrite,
};
pub mod browser;
mod cache;
pub use cache::{used as cache_usage_bytes, LIMITS_GB as CACHE_LIMITS_GB};
pub mod credentials;
pub mod db;
pub mod decoder;
pub mod device_preferences;
mod drive;
mod duplicate_policy;
pub use duplicate_policy::{
    keeps_every_favorite, matching_images, matching_images_action, run_matching_images,
    MatchingAction, MatchingChoice, MatchingCounts, MatchingImages, MatchingPreview,
    MatchingProvider, MatchingResult, MatchingStatus,
};
mod duplicates;
pub use duplicates::{duplicate_scan_status, start_duplicate_scan};
mod explore;
pub use explore::{
    explore_image, explore_motion, explore_pool_page, explore_pool_saved_page, explore_post,
    explore_post_comments, explore_post_comments_saved, explore_post_pools,
    explore_post_pools_saved, explore_post_relations, explore_post_relations_saved,
    explore_post_tags, explore_post_tags_saved, explore_post_text, explore_post_text_saved,
    explore_saved_image, explore_saved_post, explore_saved_video, explore_search,
    explore_search_saved, explore_sites, explore_totals, explore_video, saved_post_text,
    ExploreComment, ExplorePage, ExplorePoolNavigator, ExplorePoolPage, ExplorePoolPost,
    ExplorePost, ExplorePostTags, ExplorePostText, ExploreQuery, ExploreReadPreferences,
    ExploreRelatedPost, ExploreSite, ExploreSiteError, ExploreSort, ExploreTag, ExploreWindow,
};
mod explore_copies;
pub use explore_copies::ExploreCopyHistory;
mod favorite_library;
mod favorite_links;
mod favorites;
pub use favorites::{
    cancel_favorites_sync, favorite_explore_post, favorite_imports_need_reconciliation,
    favorites_sync_status, resume_explore_favorites, run_android_favorites_sync,
    run_favorites_sync, start_favorites_sync, unfavorite_explore_post, wait_for_favorites_start,
    ExploreFavorite, ExploreUnfavorite, FavoritesSyncPhase, FavoritesSyncProgress,
    FavoritesSyncProvider, FavoritesSyncStage, FavoritesSyncStart, FavoritesSyncStatus,
};
pub mod files;
mod gallery_matches;
pub use gallery_matches::explore_gallery_favorite_matches;
pub mod google;
pub mod http;
pub mod library;
mod library_move;
pub mod media;
pub mod native_share;
mod originals;
pub mod post_link;
pub use originals::{
    delete_checked, empty_trash, file_keep, keeps_every_file, preview_orig_settings,
    read_orig_settings, release_original, restore_file, save_orig_settings, set_file_keep,
    set_trash_enabled, trash_enabled, trash_page, watch_trash, FileKeep, TRASH_DAYS,
};
pub mod photos;
mod post_comments;
mod post_text;
mod read_history;
pub use files::{mark_explore_posts_read, mark_library_opened};
pub use read_history::{
    explore_history, remove_explore_history, set_explore_history_enabled, ExploreHistoryEntry,
    ExploreHistoryPage, ExploreHistoryQuery, MAX_HISTORY_REMOVALS,
};
mod remote_folder;
mod search;
mod settings;
pub use settings::{
    apply_settings, read as read_settings, recent_searches, update as update_settings,
};
mod site_removal;
mod site_tags;
pub use site_tags::{
    cancel_site_tag_refresh, site_tag_refresh_progress, start_site_tag_refresh,
    SiteTagRefreshPhase, SiteTagRefreshProgress, SiteTagRefreshStart,
};
mod source_jobs;
pub use source_jobs::refresh_file as refresh_file_tags;
mod source_matches;
pub use source_jobs::{run as run_file_provider, watch as watch_file_sources};
pub use source_matches::source_threshold;
pub use source_routes::{
    automatic_file_sources, file_providers, read_file_sources, read_source_credentials,
    retry_file_sources, save_file_source_settings, save_source_credential,
};
mod source_remote;
mod source_routes;
mod source_store;
mod subscription_feed;
pub use subscription_feed::{
    explore_subscriptions, explore_subscriptions_new, explore_subscriptions_progress,
    watch as run_explore_subscriptions, ExploreSubscriptionsPage, ExploreSubscriptionsProgress,
    ExploreSubscriptionsQuery,
};
mod subscription_remote;
mod subscription_store;
pub use subscription_store::PoolSubscription;
mod subscriptions;
pub use subscriptions::{
    pool_followed, remove_subscription_search, restore_subscription_search,
    save_subscription_searches, set_pool_followed, set_subscription_artist, set_tag_subscription,
    subscribe_search, subscription_searches, subscription_settings, subscription_tags,
    SubscriptionSettings,
};
mod sync;
pub use sync::limit_memory_arenas;
pub use sync::{
    cancel_google_sign_in, connect_sync_webdav, disconnect_sync, export_backup,
    google_sign_in_state, import_backup_bytes, read_sync_settings, request_sync,
    save_statistics_choice, start_google_sign_in, statistics_choice, sync_status,
    watch_library_sync, MAX_BACKUP_BYTES,
};
mod tags;
pub use tags::{
    add_manual_tag, file_tags, normalize as normalize_tag, suggest_tags, suppress_file_tags,
    MANUAL_CATEGORIES,
};
pub mod transfers;
mod wd14;
pub use wd14::{set_tagging_enabled, tagging_status, watch as watch_tagging};
pub mod wd14_inference;
mod wd14_model;
mod wd14_store;
mod webdav;

use std::fmt;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
    Storage(String),
    Invalid(String),
    Unavailable(&'static str),
    Remote(String),
    /// The post no longer exists on its site, so nothing can be done to it there.
    Gone(String),
    /// A booru asking for a pause (a CAPTCHA or a rate limit) that lifts by
    /// itself; `code` tells the client it may send the request again later.
    Refused {
        code: &'static str,
        message: String,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(formatter),
            Self::Sqlite(error) => error.fmt(formatter),
            Self::Storage(message)
            | Self::Invalid(message)
            | Self::Remote(message)
            | Self::Gone(message) => formatter.write_str(message),
            Self::Unavailable(message) => formatter.write_str(message),
            Self::Refused { message, .. } => formatter.write_str(message),
        }
    }
}

impl std::error::Error for Error {}
impl From<std::io::Error> for Error {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sqlite(error)
    }
}

mod tag_import;

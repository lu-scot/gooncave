pub mod accounts;
mod app;
pub mod appearance;
#[cfg(target_os = "linux")]
mod browser;
pub mod completion;
pub mod explore;
mod file_dialog;
pub mod library;
pub mod library_sources;
pub mod library_stacks;
pub mod masonry;
pub mod query;
pub mod viewer;
pub fn run() {
    #[cfg(target_os = "linux")]
    if browser::worker_requested() {
        return;
    }
    #[cfg(target_os = "ios")]
    tagger::start();
    app::run();
}

#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/media.rs"]
mod media;
#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/motion.rs"]
mod motion;
#[cfg(target_os = "ios")]
#[allow(dead_code, unused_imports)]
#[path = "../../ios/src-tauri/src/photos.rs"]
mod photos;

#[cfg(target_os = "ios")]
#[allow(dead_code)]
#[path = "../../ios/src-tauri/src/background.rs"]
mod ios_background;
#[cfg(target_os = "ios")]
mod ios_browser;
#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/browser.rs"]
#[allow(dead_code)]
mod ios_browser_engine;
#[cfg(target_os = "ios")]
mod ios_cache;
#[cfg(any(target_os = "ios", target_os = "android", test))]
#[allow(unexpected_cfgs, dead_code)]
#[path = "../../ios/src-tauri/src/share.rs"]
mod ios_inbox;
#[cfg(any(target_os = "ios", target_os = "android", test))]
mod ios_share;
#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/tagger.rs"]
mod tagger;
#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/transfers.rs"]
mod transfers;

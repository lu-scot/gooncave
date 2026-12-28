pub mod accounts;
mod app;
pub mod appearance;
#[cfg(target_os = "linux")]
mod browser;
pub mod completion;
pub mod explore;
mod file_dialog;
pub mod library;
pub mod masonry;
pub mod query;
pub mod viewer;
pub fn run() {
    #[cfg(target_os = "linux")]
    if browser::worker_requested() {
        return;
    }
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
mod ios_browser;
#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/browser.rs"]
#[allow(dead_code)]
mod ios_browser_engine;

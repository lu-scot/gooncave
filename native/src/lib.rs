pub mod accounts;
mod app;
pub mod completion;
pub mod explore;
pub mod library;
pub mod masonry;
pub mod query;
pub mod viewer;
pub use app::run;

#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/media.rs"]
mod media;
#[cfg(target_os = "ios")]
#[path = "../../ios/src-tauri/src/motion.rs"]
mod motion;

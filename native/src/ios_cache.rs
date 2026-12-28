use objc2_foundation::{NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask};
use std::path::PathBuf;

pub(crate) fn directory() -> Option<PathBuf> {
    let url = NSFileManager::defaultManager()
        .URLForDirectory_inDomain_appropriateForURL_create_error(
            NSSearchPathDirectory::CachesDirectory,
            NSSearchPathDomainMask::UserDomainMask,
            None,
            true,
        )
        .ok()?;
    Some(PathBuf::from(url.path()?.to_string()))
}

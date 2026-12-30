//! Updates on Windows: the core downloads the installer of GitHub's latest release, and the window
//! starts it once this process has ended, because Windows cannot replace a program that runs.
use super::*;
use gooncave_core::{
    app_update::{installer, Updater},
    eprintln,
};

const INSTALLER: &str = "GoonCave-windows-x64.exe";

pub(super) struct Installer {
    directory: PathBuf,
    ready: Arc<Mutex<Option<PathBuf>>>,
}

impl Installer {
    /// Keeps installers in `data`/update, and removes the one a finished update left there.
    pub(super) fn new(data: &std::path::Path) -> Self {
        let directory = data.join("update");
        if let Err(error) = std::fs::remove_dir_all(&directory) {
            if error.kind() != std::io::ErrorKind::NotFound {
                eprintln!("[developer] Cannot remove the installer of an earlier update: {error}");
            }
        }
        Self {
            directory,
            ready: Arc::default(),
        }
    }
}

impl Updater for Installer {
    fn install(&self, progress: Box<dyn Fn(u8) + Send + Sync>) -> Pending<bool> {
        let (directory, ready) = (self.directory.clone(), self.ready.clone());
        Box::pin(async move {
            let path = installer::download(INSTALLER, &directory, &*progress)
                .await
                .map_err(|error| error.to_string())?;
            let found = path.is_some();
            *ready.lock().unwrap_or_else(|p| p.into_inner()) = path;
            Ok(found)
        })
    }

    fn restart(&self) {
        let path = self.ready.lock().unwrap_or_else(|p| p.into_inner());
        send(&json!({"restart": true, "installer": *path}));
    }
}

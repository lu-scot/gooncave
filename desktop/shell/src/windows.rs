//! Updates on Windows: the core downloads the installer of GitHub's latest release, and the window
//! starts it once this process has ended, because Windows cannot replace a program that runs. An
//! update whose Restart nobody pressed is installed at the next start.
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
    /// Keeps installers in `data`/update.
    pub(super) fn new(data: &std::path::Path) -> Self {
        Self {
            directory: data.join("update"),
            ready: Arc::default(),
        }
    }

    /// Hands the window the installer an earlier run left waiting. True when there is one: this
    /// process then has to end.
    pub(super) async fn run_waiting(&self) -> bool {
        let Some(path) = installer::waiting(INSTALLER, &self.directory) else {
            return false;
        };
        *self.ready.lock().unwrap_or_else(|p| p.into_inner()) = Some(path);
        self.restart();
        // The window answers once it has read the line. It takes an end before that for a crash.
        let mut lines = tokio::io::BufReader::new(tokio::io::stdin()).lines();
        if let Err(error) = lines.next_line().await {
            eprintln!("Cannot read from the GoonCave window: {error}");
        }
        true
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

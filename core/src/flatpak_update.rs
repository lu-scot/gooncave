//! Updates through the Flatpak portal, which installs a new version of the app that asks for it.
//! It needs no permission in the manifest: every sandbox may talk to the portals. The system asks
//! the person to allow it the first time, and only while the GoonCave window has the focus.
use crate::{
    app_update::{application_id, Updater},
    browser::Pending,
};
use futures_util::StreamExt;
use std::collections::HashMap;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value as Variant};

type Options = HashMap<&'static str, Variant<'static>>;
type Info = HashMap<String, OwnedValue>;

#[zbus::proxy(
    interface = "org.freedesktop.portal.Flatpak",
    default_service = "org.freedesktop.portal.Flatpak",
    default_path = "/org/freedesktop/portal/Flatpak"
)]
trait Flatpak {
    fn create_update_monitor(&self, options: Options) -> zbus::Result<OwnedObjectPath>;
}

#[zbus::proxy(
    interface = "org.freedesktop.portal.Flatpak.UpdateMonitor",
    default_service = "org.freedesktop.portal.Flatpak",
    assume_defaults = false
)]
trait UpdateMonitor {
    fn update(&self, parent_window: &str, options: Options) -> zbus::Result<()>;
    fn close(&self) -> zbus::Result<()>;
    #[zbus(signal)]
    fn progress(&self, info: Info) -> zbus::Result<()>;
}

/// One `Progress` signal of the portal.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Running(u8),
    Empty,
    Done,
    Failed(String),
}

pub fn step(info: &Info) -> Step {
    let number = |name: &str| {
        info.get(name)
            .and_then(|value| u32::try_from(value).ok())
            .unwrap_or_default()
    };
    match number("status") {
        0 => {
            // The app and its runtime are separate operations, each counting to 100.
            let operations = number("n_ops").max(1);
            let done = number("op")
                .saturating_mul(100)
                .saturating_add(number("progress"));
            Step::Running((done / operations).min(100) as u8)
        }
        1 => Step::Empty,
        2 => Step::Done,
        _ => Step::Failed(
            info.get("error_message")
                .and_then(|value| <&str>::try_from(value).ok())
                .unwrap_or("the portal gave no reason")
                .to_owned(),
        ),
    }
}

// An empty transaction can also mean the software center already updated this sandbox's app.
pub fn app_commit(info: &str) -> Result<&str, String> {
    info.lines()
        .find_map(|line| line.strip_prefix("app-commit="))
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Flatpak did not report the app commit".to_owned())
}

async fn already_updated() -> Result<bool, String> {
    let running = tokio::fs::read_to_string("/.flatpak-info")
        .await
        .map_err(|e| e.to_string())?;
    let installed = tokio::process::Command::new("flatpak-spawn")
        .args(["--latest-version", "grep", "^app-commit=", "/.flatpak-info"])
        .kill_on_drop(true)
        .output()
        .await
        .map_err(|e| e.to_string())?;
    if !installed.status.success() {
        return Err(format!(
            "Cannot check the installed Flatpak ({})",
            installed.status
        ));
    }
    Ok(app_commit(&running)? != app_commit(&String::from_utf8_lossy(&installed.stdout))?)
}

async fn install(progress: Box<dyn Fn(u8) + Send + Sync>) -> zbus::Result<Result<bool, String>> {
    // The portal ends the update when this connection closes, so it lives until the last signal.
    let connection = zbus::Connection::session().await?;
    let path = FlatpakProxy::new(&connection)
        .await?
        .create_update_monitor(Options::new())
        .await?;
    let monitor = UpdateMonitorProxy::new(&connection, path).await?;
    let mut owners = monitor.inner().receive_owner_changed().await?;
    let mut signals = monitor.receive_progress().await?;
    monitor.update("", Options::new()).await?;
    let result = loop {
        let signal = tokio::select! {
            _ = owners.next() => return Ok(Err("the Flatpak portal disconnected".to_owned())),
            signal = signals.next() => signal,
        };
        let Some(signal) = signal else {
            break Err("the portal stopped answering".to_owned());
        };
        match step(&signal.args()?.info) {
            Step::Running(percent) => progress(percent),
            Step::Empty => break already_updated().await,
            Step::Done => break Ok(true),
            Step::Failed(error) => break Err(error),
        }
    };
    if let Err(error) = monitor.close().await {
        eprintln!("[developer] Cannot close the update monitor: {error}");
    }
    Ok(result)
}

pub struct Portal {
    restart: Box<dyn Fn() + Send + Sync>,
}

impl Portal {
    /// Only offer a release to the Flatpak identity that publishes it.
    pub fn for_app(app_id: &str, restart: impl Fn() + Send + Sync + 'static) -> Option<Self> {
        let info = std::fs::read_to_string("/.flatpak-info").ok()?;
        (application_id(&info) == Some(app_id)).then(|| Self {
            restart: Box::new(restart),
        })
    }
}

impl Updater for Portal {
    fn install(&self, progress: Box<dyn Fn(u8) + Send + Sync>) -> Pending<bool> {
        Box::pin(async move {
            install(progress)
                .await
                .unwrap_or_else(|error| Err(error.to_string()))
        })
    }

    fn restart(&self) {
        (self.restart)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_of_range_portal_progress_is_bounded_and_errors_have_a_fallback() {
        let mut info = Info::from([
            ("status".into(), OwnedValue::from(0u32)),
            ("n_ops".into(), OwnedValue::from(0u32)),
            ("op".into(), OwnedValue::from(u32::MAX)),
            ("progress".into(), OwnedValue::from(u32::MAX)),
        ]);
        assert_eq!(step(&info), Step::Running(100));
        info.insert("status".into(), OwnedValue::from(3u32));
        assert_eq!(
            step(&info),
            Step::Failed("the portal gave no reason".into())
        );
    }

    #[test]
    fn app_commit_ignores_runtime_and_rejects_missing_values() {
        assert_eq!(
            app_commit("runtime-commit=runtime\napp-commit=installed\n"),
            Ok("installed")
        );
        assert!(app_commit("runtime-commit=runtime\napp-commit=\n").is_err());
        assert!(app_commit("runtime-commit=runtime\n").is_err());
    }

    #[test]
    fn only_the_application_section_identifies_the_sandbox() {
        assert_eq!(
            application_id("[Runtime]\nname=runtime\n[Application]\nname=app.gooncave.desktop\n"),
            Some("app.gooncave.desktop")
        );
        assert_eq!(
            application_id("[Application]\nother=1\n[Context]\nname=other"),
            None
        );
    }
}

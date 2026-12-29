#[cfg(target_os = "linux")]
mod linux {
    use gtk::{gio, gio::prelude::*, glib};
    use makepad_widgets::makepad_platform::thread::SignalToUI;
    use std::{
        sync::atomic::{AtomicBool, Ordering},
        thread,
    };

    static ONLINE: AtomicBool = AtomicBool::new(true);

    pub(super) fn online() -> bool {
        ONLINE.load(Ordering::Relaxed)
    }

    fn set_online(available: bool) {
        if ONLINE.swap(available, Ordering::Relaxed) != available {
            SignalToUI::set_ui_signal();
        }
    }

    pub(in crate::app) fn watch_during(run: impl FnOnce()) {
        thread::scope(|scope| {
            let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
            scope.spawn(move || {
                let context = glib::MainContext::new();
                if let Err(error) = context.with_thread_default(|| {
                    let appearance = super::super::system_appearance::watch();
                    let monitor = gio::NetworkMonitor::default();
                    let change =
                        monitor.connect_network_changed(|_, available| set_online(available));
                    set_online(monitor.is_network_available());
                    let loop_ = glib::MainLoop::new(Some(&context), false);
                    let shutdown = loop_.clone();
                    context.spawn(async move {
                        let _ = stopped.await;
                        shutdown.quit();
                    });
                    loop_.run();
                    monitor.disconnect(change);
                    if let Some(stop) = appearance {
                        stop();
                    }
                }) {
                    gooncave_core::eprintln!(
                        "[developer] Could not watch network availability: {error}"
                    );
                }
            });
            run();
            let _ = stop.send(());
        });
    }
}

#[cfg(target_os = "linux")]
pub(super) use linux::watch_during;

pub(super) fn online() -> bool {
    #[cfg(target_os = "linux")]
    return linux::online();
    #[cfg(target_os = "android")]
    return super::android_runtime::online();
    #[cfg(not(any(target_os = "linux", target_os = "android")))]
    true
}

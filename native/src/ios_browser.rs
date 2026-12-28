use dispatch2::DispatchQueue;
use objc2::MainThreadMarker;
use objc2_ui_kit::UIApplication;

/// The Makepad window already exists when the library worker starts.
pub(crate) fn start() {
    DispatchQueue::main().exec_async(|| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let root = UIApplication::sharedApplication(mtm)
            .keyWindow()
            .and_then(|window| window.rootViewController());
        match root {
            Some(root) => crate::ios_browser_engine::start(root, mtm),
            None => gooncave_core::eprintln!(
                "[developer] Cannot find the app window for the provider browser"
            ),
        }
    });
}

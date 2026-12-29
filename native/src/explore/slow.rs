//! Sites that keep the others of a search waiting, and the way to drop them from it.

use std::{
    future::Future,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};
use tokio::sync::Notify;

const SLOW_AFTER: Duration = Duration::from_secs(4);

struct Site {
    name: String,
    skip: Arc<Notify>,
}

/// Shared by the search that fills it and the screen that shows it.
#[derive(Clone, Default)]
pub struct SlowSites(Arc<Mutex<Vec<Site>>>);

/// Takes its site off the list when the request ends or is dropped.
struct Listed<'a> {
    sites: &'a SlowSites,
    skip: Arc<Notify>,
}

impl Drop for Listed<'_> {
    fn drop(&mut self) {
        self.sites
            .lock()
            .retain(|site| !Arc::ptr_eq(&site.skip, &self.skip));
        makepad_widgets::SignalToUI::set_ui_signal();
    }
}

impl SlowSites {
    fn lock(&self) -> MutexGuard<'_, Vec<Site>> {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn names(&self) -> Vec<String> {
        self.lock().iter().map(|site| site.name.clone()).collect()
    }

    pub fn skip(&self, name: &str) {
        for site in self.lock().iter().filter(|site| site.name == name) {
            site.skip.notify_one();
        }
    }

    /// Waits for `request`, listing `name` once it is slow. None when the reader skipped it.
    pub(super) async fn watch<T>(
        &self,
        name: &str,
        request: impl Future<Output = T>,
    ) -> Option<T> {
        tokio::pin!(request);
        tokio::select! {
            answer = &mut request => return Some(answer),
            _ = tokio::time::sleep(SLOW_AFTER) => {}
        }
        let skip = Arc::new(Notify::new());
        self.lock().push(Site {
            name: name.into(),
            skip: skip.clone(),
        });
        let listed = Listed { sites: self, skip };
        makepad_widgets::SignalToUI::set_ui_signal();
        tokio::select! {
            answer = &mut request => Some(answer),
            _ = listed.skip.notified() => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(test: impl Future<Output = ()>) {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .start_paused(true)
            .build()
            .unwrap()
            .block_on(test);
    }

    #[test]
    fn a_slow_site_is_listed_until_it_answers() {
        run(async {
            let sites = SlowSites::default();
            let answer = sites.watch("Quick", async { 1 }).await;
            assert_eq!(answer, Some(1));
            let request = sites.watch("Slow", async {
                tokio::time::sleep(SLOW_AFTER * 2).await;
                assert_eq!(sites.names(), ["Slow"]);
                2
            });
            assert_eq!(request.await, Some(2));
            assert!(sites.names().is_empty());
        });
    }

    #[test]
    fn skipping_drops_only_that_site() {
        run(async {
            let sites = SlowSites::default();
            let skip = async {
                tokio::time::sleep(SLOW_AFTER * 2).await;
                sites.skip("Stuck");
            };
            let late = async {
                tokio::time::sleep(SLOW_AFTER * 3).await;
                3
            };
            let (stuck, late, ()) = tokio::join!(
                sites.watch("Stuck", std::future::pending::<()>()),
                sites.watch("Late", late),
                skip
            );
            assert_eq!((stuck, late), (None, Some(3)));
        });
    }

    #[test]
    fn an_abandoned_search_leaves_no_notice() {
        run(async {
            let sites = SlowSites::default();
            let search = sites.watch("Stuck", std::future::pending::<()>());
            assert!(tokio::time::timeout(SLOW_AFTER * 2, search).await.is_err());
            assert!(sites.names().is_empty());
        });
    }
}

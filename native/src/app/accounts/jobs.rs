use crate::accounts::{
    self,
    form::{Action, DetectRequest, DETECT_TIMEOUT_MS},
    Access, Detection, Removal, Site,
};
use gooncave_core::db::Database;
use std::time::Duration;

pub(in crate::app) enum Job {
    List,
    Detect(DetectRequest),
    Check(String),
    SignIn(String),
    Removal(String),
    Write(Action),
    Options(String, serde_json::Value),
}
pub(in crate::app) enum Outcome {
    List(Vec<Site>),
    Detection(DetectRequest, Result<Detection, String>),
    Checked(String, Access),
    Cancelled,
    Confirm(String, Removal),
    Saved(Site, bool),
    Options(Site),
    Removed(String),
}
impl Job {
    pub(in crate::app) fn probe(&self) -> bool {
        !matches!(self, Self::Write(_) | Self::Options(..) | Self::SignIn(_))
    }
    pub(in crate::app) async fn run(self, db: &Database) -> Result<Outcome, String> {
        Ok(match self {
            Self::List => Outcome::List(accounts::list(db).await?),
            Self::Detect(request) => {
                let result = tokio::time::timeout(
                    Duration::from_millis(DETECT_TIMEOUT_MS),
                    accounts::detect(&request.base_url),
                )
                .await
                .unwrap_or_else(|_| Err("Engine detection timed out. Try again.".into()));
                Outcome::Detection(request, result)
            }
            Self::SignIn(id) => match gooncave_core::account_sign_in(db, id.clone())
                .await
                .map_err(|e| e.to_string())?
            {
                Some((cookie, username)) => {
                    let mut patch = serde_json::json!({"sessionCookie": cookie});
                    if let Some(username) = username {
                        patch["username"] = username.into();
                    }
                    Outcome::Saved(accounts::update(db, id, patch).await?, true)
                }
                None => Outcome::Cancelled,
            },
            Self::Check(id) => Outcome::Checked(id.clone(), accounts::test(db, id).await?),
            Self::Removal(id) => Outcome::Confirm(id.clone(), accounts::removal(db, id).await?),
            Self::Options(id, patch) => Outcome::Options(accounts::update(db, id, patch).await?),
            Self::Write(Action::Create(body)) => {
                Outcome::Saved(accounts::create(db, body).await?, true)
            }
            Self::Write(Action::Update { id, patch, check }) => {
                Outcome::Saved(accounts::update(db, id, patch).await?, check)
            }
            Self::Write(Action::Remove {
                id,
                delete_downloaded,
            }) => {
                accounts::remove(db, id.clone(), delete_downloaded).await?;
                Outcome::Removed(id)
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn save_and_remove_only_the_selected_site() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        let make = |name: &str| {
            Job::Write(Action::Create(
                serde_json::json!({"name":name,"engine":"e621","baseUrl":format!("https://{name}.example.invalid"),"enabled":true}),
            ))
        };
        let Outcome::Saved(first, true) = make("first").run(&db).await.unwrap() else {
            panic!()
        };
        make("second").run(&db).await.unwrap();
        let Outcome::Saved(site, false) = Job::Write(Action::Update {
            id: first.id.clone(),
            patch: serde_json::json!({"enabled":false}),
            check: false,
        })
        .run(&db)
        .await
        .unwrap() else {
            panic!()
        };
        assert!(!site.enabled);
        let Outcome::Options(changed) = Job::Options(
            site.id.clone(),
            serde_json::json!({"siteAutoSyncMidnight":false,"siteReverseSyncEnabled":true}),
        )
        .run(&db)
        .await
        .unwrap() else {
            panic!()
        };
        assert!(
            !changed.site_auto_sync_midnight
                && changed.site_reverse_sync_enabled
                && !changed.enabled
        );
        let Outcome::Confirm(id, counts) = Job::Removal(first.id).run(&db).await.unwrap() else {
            panic!()
        };
        assert_eq!(counts.online_only + counts.downloaded, 0);
        Job::Write(Action::Remove {
            id,
            delete_downloaded: false,
        })
        .run(&db)
        .await
        .unwrap();
        let Outcome::List(sites) = Job::List.run(&db).await.unwrap() else {
            panic!()
        };
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].name, "second");
    }
}

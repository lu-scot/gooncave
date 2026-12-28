use super::*;
use serde::Deserialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchingChoice {
    #[default]
    Off,
    FavoriteAll,
    PreferredOnly,
}

impl MatchingChoice {
    fn policy(self) -> Result<&'static str> {
        match self {
            Self::FavoriteAll => Ok("favorite_all"),
            Self::PreferredOnly => Ok("preferred_only"),
            Self::Off => Err(Error::Invalid("Choose a policy to preview.".into())),
        }
    }
}

#[derive(Clone, Debug)]
pub struct MatchingProvider {
    pub key: String,
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeSettings {
    enabled: bool,
    style: Option<MatchingChoice>,
    preferred_providers: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct Run {
    status: String,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NativeStatus {
    latest_run: Option<Run>,
    queued: bool,
}

#[derive(Debug)]
pub struct MatchingStatus {
    pub running: bool,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct MatchingImages {
    pub choice: MatchingChoice,
    pub preferred: Vec<String>,
    pub providers: Vec<MatchingProvider>,
    pub thumbnails: bool,
    pub keep_all: bool,
    pub status: MatchingStatus,
}

#[derive(Debug, Deserialize)]
pub struct MatchingCounts {
    pub removed: u64,
    pub deleted: u64,
}

#[derive(Debug, Deserialize)]
pub struct MatchingPreview {
    pub id: String,
    pub counts: MatchingCounts,
    status: String,
    error: Option<String>,
}

pub enum MatchingAction {
    Load,
    Status,
    Disable,
    Preview(MatchingChoice, Vec<String>),
    Confirm { id: String, approved_losses: bool },
    Thumbnails(bool),
    Retry,
}

#[derive(Debug)]
pub enum MatchingResult {
    Loaded(MatchingImages),
    Status(MatchingStatus),
    Preview(MatchingPreview),
}

fn parse<T: serde::de::DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|error| {
        Error::Storage(format!(
            "Could not read the matching images policy. {error}"
        ))
    })
}

async fn status(db: &Database) -> Result<MatchingStatus> {
    let status: NativeStatus = parse(policy_status(db).await?)?;
    Ok(MatchingStatus {
        running: status.queued
            || status
                .latest_run
                .as_ref()
                .is_some_and(|run| run.status == "running"),
        error: status.latest_run.and_then(|run| run.error),
    })
}

pub async fn matching_images(db: &Database) -> Result<MatchingImages> {
    let sites = boorus::sites(db).await?;
    let saved: NativeSettings = parse(settings_for_sites(db, &sites).await?)?;
    let (thumbnails, keep_all) = db
        .call(|c| {
            Ok((
                duplicates::uses_thumbnails(c)?,
                crate::originals::keeps_every_file(c)?,
            ))
        })
        .await?;
    Ok(MatchingImages {
        choice: if saved.enabled {
            saved.style.unwrap_or_default()
        } else {
            MatchingChoice::Off
        },
        preferred: saved.preferred_providers,
        providers: sites
            .into_iter()
            .map(|site| MatchingProvider {
                key: remote::provider(&site),
                name: site.name,
                url: site.base,
            })
            .collect(),
        thumbnails,
        keep_all,
        status: status(db).await?,
    })
}

pub async fn matching_images_action(
    db: &Database,
    action: MatchingAction,
) -> Result<MatchingResult> {
    match action {
        MatchingAction::Load => {}
        MatchingAction::Status => return Ok(MatchingResult::Status(status(db).await?)),
        MatchingAction::Disable => {
            disable_policy(db).await?;
        }
        MatchingAction::Preview(choice, preferred) => {
            let preview: MatchingPreview =
                parse(preview_policy(db, choice.policy()?, preferred).await?)?;
            if preview.status != "ready" {
                return Err(Error::Storage(
                    preview
                        .error
                        .unwrap_or_else(|| "GoonCave could not look for copies.".into()),
                ));
            }
            return Ok(MatchingResult::Preview(preview));
        }
        MatchingAction::Confirm {
            id,
            approved_losses,
        } => {
            confirm_policy(db, id, approved_losses)
                .await?
                .map_err(|message| Error::Invalid(message.into()))?;
        }
        MatchingAction::Thumbnails(enabled) => {
            if db
                .call(|conn| crate::originals::keeps_every_file(conn))
                .await?
            {
                return Err(Error::Invalid(
                    "This device keeps every file and compares the originals.".into(),
                ));
            }
            set_thumbnails(db, enabled).await?;
        }
        MatchingAction::Retry => db.call(|c| request(c, "manual-retry")).await?,
    }
    Ok(MatchingResult::Loaded(matching_images(db).await?))
}

pub async fn run_matching_images(db: Database) {
    watch(db).await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_native_preview_with_losses_needs_explicit_consent_to_queue() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        let id = db
            .call(|conn| {
                let id = create_run(
                    conn,
                    "preview",
                    &Policy {
                        style: "favorite_all".into(),
                        preferred: Vec::new(),
                    },
                    "settings-preview",
                )?;
                conn.execute(
                    "UPDATE duplicate_policy_runs SET status='ready', deleted=1 WHERE id=?1",
                    [&id],
                )?;
                Ok(id)
            })
            .await
            .unwrap();
        let action = |approved_losses| MatchingAction::Confirm {
            id: id.clone(),
            approved_losses,
        };
        assert!(matching_images_action(&db, action(false)).await.is_err());
        let before = matching_images(&db).await.unwrap();
        assert_eq!(before.choice, MatchingChoice::Off);
        assert!(!before.status.running);
        let MatchingResult::Loaded(after) =
            matching_images_action(&db, action(true)).await.unwrap()
        else {
            panic!("Expected updated policy");
        };
        assert_eq!(after.choice, MatchingChoice::FavoriteAll);
        assert!(after.status.running);
    }
}

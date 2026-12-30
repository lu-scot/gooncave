//! Downloads the installer attached to GitHub's latest release, for a shell that runs it itself.

use std::{
    io::Write,
    path::{Path, PathBuf},
    time::Duration,
};

use futures_util::StreamExt;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::{Error, Result};

/// The longest wait for more bytes; the whole download has no limit, as it depends on the connection.
const STALLED: Duration = Duration::from_secs(30);

/// Saves the latest release's file `name` in `directory`, passing the percent done to `progress`.
/// `None` when the release does not have it. The file exists only once its size and SHA-256 match
/// what GitHub says of it.
pub async fn download(
    name: &str,
    directory: &Path,
    progress: &(dyn Fn(u8) + Send + Sync),
) -> Result<Option<PathBuf>> {
    save(&super::latest().await?, name, directory, progress).await
}

async fn save(
    release: &Value,
    name: &str,
    directory: &Path,
    progress: &(dyn Fn(u8) + Send + Sync),
) -> Result<Option<PathBuf>> {
    let Some(asset) = release["assets"]
        .as_array()
        .and_then(|assets| assets.iter().find(|asset| asset["name"] == name))
    else {
        return Ok(None);
    };
    let (Some(url), Some(size), Some(digest)) = (
        asset["browser_download_url"].as_str(),
        asset["size"].as_u64().filter(|size| *size > 0),
        asset["digest"]
            .as_str()
            .and_then(|digest| digest.strip_prefix("sha256:")),
    ) else {
        return Err(Error::Remote(format!(
            "GitHub gave no address, size or SHA-256 for {name}"
        )));
    };
    let failed = |error: reqwest::Error| Error::Remote(format!("Cannot download {name}: {error}"));
    let response = reqwest::Client::builder()
        .read_timeout(STALLED)
        .user_agent("GoonCave")
        .build()
        .map_err(failed)?
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(failed)?;
    tokio::fs::create_dir_all(directory).await?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    let mut hash = Sha256::new();
    let mut received = 0u64;
    let mut stream = response.bytes_stream();
    while let Some(bytes) = stream.next().await {
        let bytes = bytes.map_err(failed)?;
        received += bytes.len() as u64;
        if received > size {
            break;
        }
        hash.update(&bytes);
        file.write_all(&bytes)?;
        progress((received * 100 / size) as u8);
    }
    let hash: String = hash
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    if received != size || !hash.eq_ignore_ascii_case(digest) {
        return Err(Error::Remote(format!(
            "{name} did not arrive as GitHub describes it"
        )));
    }
    file.as_file().sync_all()?;
    let path = directory.join(name);
    file.persist(&path).map_err(|error| error.error)?;
    Ok(Some(path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Mutex;

    const NAME: &str = "GoonCave-windows-x64.exe";
    const BODY: &[u8] = b"installer";

    async fn release(size: usize, digest: &str) -> Value {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let app = axum::Router::new().route("/file", axum::routing::get(|| async { BODY }));
        tokio::spawn(async { axum::serve(listener, app).await.unwrap() });
        json!({"assets": [
            {"name": "GoonCave-iphone.ipa"},
            {"name": NAME, "browser_download_url": url, "size": size, "digest": digest},
        ]})
    }

    fn digest(bytes: &[u8]) -> String {
        let hash = Sha256::digest(bytes);
        let hex: String = hash.iter().map(|byte| format!("{byte:02x}")).collect();
        format!("sha256:{hex}")
    }

    #[tokio::test]
    async fn the_release_file_is_saved_once_it_matches() {
        let directory = tempfile::tempdir().unwrap();
        let shown = Mutex::new(Vec::new());
        let saved = save(
            &release(BODY.len(), &digest(BODY)).await,
            NAME,
            &directory.path().join("update"),
            &|percent| shown.lock().unwrap().push(percent),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(saved, directory.path().join("update").join(NAME));
        assert_eq!(std::fs::read(saved).unwrap(), BODY);
        assert_eq!(shown.lock().unwrap().last(), Some(&100));
    }

    #[tokio::test]
    async fn a_file_unlike_the_one_github_describes_is_not_kept() {
        for (size, digest) in [
            (BODY.len(), digest(b"other")),
            (BODY.len() - 1, digest(&BODY[..BODY.len() - 1])),
            (BODY.len() + 1, digest(BODY)),
            (BODY.len(), String::new()),
        ] {
            let directory = tempfile::tempdir().unwrap();
            let release = release(size, &digest).await;
            assert!(save(&release, NAME, directory.path(), &|_| {})
                .await
                .is_err());
            assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
        }
    }

    #[tokio::test]
    async fn a_release_without_the_file_has_nothing_to_install() {
        let directory = tempfile::tempdir().unwrap();
        let release = json!({"assets": [{"name": "GoonCave-iphone.ipa"}]});
        let saved = save(&release, NAME, directory.path(), &|_| {}).await;
        assert_eq!(saved.unwrap(), None);
    }
}

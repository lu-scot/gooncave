//! Where the reader was when a phone closed the app (ADR 0018): `place`, the page and the position
//! in it, and `list`, the posts loaded in Explore. The frontend writes and reads both; the core only
//! keeps them, in the cache, so they are neither synced nor in backups.
use crate::{cache, db::Database, Error, Result};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, State},
    http::header,
    response::IntoResponse,
    routing::get,
    Json, Router,
};

/// The list holds at most 3000 posts of about 2.7 KB; the largest measured is 33 KB.
const MAX_LIST_BYTES: usize = 32 * 1024 * 1024;

pub(crate) fn routes() -> Router<Database> {
    let part = |key: &'static str| {
        get(move |State(db): State<Database>| read(db, key))
            .put(move |State(db): State<Database>, body: Bytes| write(db, key, body))
    };
    Router::new()
        .route("/resume/place", part("resume:place"))
        .route(
            "/resume/list",
            part("resume:list").layer(DefaultBodyLimit::max(MAX_LIST_BYTES)),
        )
}

async fn read(db: Database, key: &str) -> Result<impl IntoResponse> {
    let saved = cache::get(&db, key).await?;
    let body = saved.map_or_else(|| b"null".to_vec(), |entry| entry.bytes);
    Ok(([(header::CONTENT_TYPE, "application/json")], body))
}

async fn write(db: Database, key: &str, body: Bytes) -> Result<Json<()>> {
    serde_json::from_slice::<serde::de::IgnoredAny>(&body)
        .map_err(|_| Error::Invalid("Supply the place as JSON.".into()))?;
    cache::put(&db, key, "resume", "application/json", &body).await?;
    Ok(Json(()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::Body,
        http::{Request, StatusCode},
    };
    use tower::ServiceExt;

    async fn ask(db: &Database, method: &str, part: &str, body: &str) -> (StatusCode, String) {
        let request = Request::builder()
            .method(method)
            .uri(format!("/resume/{part}"))
            .body(Body::from(body.to_owned()))
            .unwrap();
        let answer = routes().with_state(db.clone()).oneshot(request).await;
        let answer = answer.unwrap();
        let status = answer.status();
        let body = axum::body::to_bytes(answer.into_body(), usize::MAX).await;
        (status, String::from_utf8(body.unwrap().to_vec()).unwrap())
    }

    #[tokio::test]
    async fn each_part_reads_back_as_last_written_and_null_before() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("data"), &dir.path().join("library")).unwrap();
        assert_eq!(ask(&db, "GET", "place", "").await.1, "null");
        for page in ["1", "2"] {
            let saved = ask(&db, "PUT", "place", &format!("{{\"page\":{page}}}")).await;
            assert_eq!(saved.0, StatusCode::OK);
        }
        assert_eq!(ask(&db, "GET", "place", "").await.1, "{\"page\":2}");
        assert_eq!(ask(&db, "GET", "list", "").await.1, "null");
        // Larger than the 64 KB other requests may send.
        let list = format!("[\"{}\"]", "x".repeat(3 * 1024 * 1024));
        let saved = ask(&db, "PUT", "list", &list).await;
        assert_eq!(saved.0, StatusCode::OK);
        assert_eq!(ask(&db, "GET", "list", "").await.1, list);
        let refused = ask(&db, "PUT", "place", "{").await;
        assert_eq!(refused.0, StatusCode::BAD_REQUEST);
        assert_eq!(ask(&db, "GET", "place", "").await.1, "{\"page\":2}");
    }
}

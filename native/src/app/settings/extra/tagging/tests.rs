use super::*;

fn status() -> Status {
    serde_json::from_value(serde_json::json!({
        "available": true, "enabled": true, "modelBytes": 100,
        "total": 10, "completed": 12, "state": "downloading",
        "downloadedBytes": 120, "failed": 0, "error": null
    }))
    .unwrap()
}

#[test]
fn progress_never_exceeds_its_total_and_off_has_no_progress() {
    let mut status = status();
    assert_eq!(status.progress(false), Some((100, 100)));
    status.state = "ready".into();
    assert_eq!(status.progress(true), Some((10, 10)));
    assert_eq!(status.progress(false), None);
    status.enabled = false;
    assert_eq!(status.progress(true), None);
    assert!(status.lines(false).iter().any(|line| line.contains("off")));
}

#[test]
fn unavailable_and_busy_states_cannot_toggle_tagging() {
    let mut status = status();
    status.available = false;
    let mut state = State {
        status: Some(Ok(status)),
        ..Default::default()
    };
    assert!(state.action().is_none());
    assert_eq!(state.button(), "Unavailable");
    state.status = Some(Ok(super::tests::status()));
    assert_eq!(state.action(), Some(Action::Tagging(false)));
    state.busy = true;
    assert!(state.action().is_none());
    state.busy = false;
    state.status = Some(Err("database unavailable".into()));
    assert_eq!(state.action(), Some(Action::TaggingRetry));
}

#[tokio::test]
async fn status_and_disable_use_local_settings() {
    let temporary = tempfile::tempdir().unwrap();
    let db = Database::open(
        &temporary.path().join("data"),
        &temporary.path().join("library"),
    )
    .unwrap();
    let before = Job::Status.run(&db).await.unwrap();
    assert!(!before.enabled);
    let after = Job::Enable(false).run(&db).await.unwrap();
    assert!(!after.enabled);
    assert_eq!(before.model_bytes, after.model_bytes);
    assert_eq!(after.state, "idle");
}

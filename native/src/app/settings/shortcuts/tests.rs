use super::*;

fn key(code: KeyCode, shift: bool) -> KeyEvent {
    KeyEvent {
        key_code: code,
        modifiers: KeyModifiers {
            shift,
            ..Default::default()
        },
        is_repeat: false,
        time: 0.,
    }
}

#[test]
fn partial_bindings_restore_defaults_and_keep_contexts_separate() {
    let bindings = Bindings::from_value(
        &json!({"fullscreen":" ", "prev":"a", "next":"", "dialogConfirm":"a", "unknown":"z"}),
    );
    assert_eq!(
        bindings.action("a", Context::Detail),
        Some(ShortcutAction::Prev)
    );
    assert_eq!(
        bindings.action("a", Context::Dialog),
        Some(ShortcutAction::DialogConfirm)
    );
    assert!(bindings.conflicts(ShortcutAction::Prev).is_empty());
    assert_eq!(
        bindings.action("f", Context::Detail),
        Some(ShortcutAction::Fullscreen)
    );
    assert_eq!(
        bindings.action("ArrowRight", Context::Detail),
        Some(ShortcutAction::Next)
    );
    let mut conflicting = bindings.clone();
    conflicting.0[ShortcutAction::Next as usize] = "a".into();
    assert_eq!(
        conflicting.conflicts(ShortcutAction::Prev),
        vec![ShortcutAction::Next]
    );
    assert_eq!(Bindings::from_value(&conflicting.value()), conflicting);
}

#[test]
fn native_keys_match_web_bindings_without_stealing_modifiers() {
    let bindings = Bindings::default();
    for (code, shift, action) in [
        (KeyCode::Equals, true, Some(ShortcutAction::VoteUp)),
        (KeyCode::NumpadAdd, false, Some(ShortcutAction::VoteUp)),
        (KeyCode::Minus, false, Some(ShortcutAction::VoteDown)),
        (KeyCode::Minus, true, None),
        (KeyCode::Space, false, Some(ShortcutAction::PlayPause)),
        (KeyCode::KeyF, false, Some(ShortcutAction::Fullscreen)),
        (KeyCode::ArrowLeft, false, Some(ShortcutAction::Prev)),
    ] {
        assert_eq!(
            bindings.event_action(&key(code, shift), Context::Detail),
            action
        );
    }
    let mut modified = key(KeyCode::KeyF, false);
    modified.modifiers.control = true;
    assert_eq!(bindings.event_action(&modified, Context::Detail), None);
    assert_eq!(key_name(&key(KeyCode::Tab, false)), None);
}

#[tokio::test]
async fn bindings_round_trip_through_settings() {
    let dir = tempfile::tempdir().unwrap();
    let db = Database::open(&dir.path().join("db.sqlite"), &dir.path().join("library")).unwrap();
    let mut bindings = Job::Read.run(&db).await.unwrap();
    assert_eq!(bindings, Bindings::default());
    bindings.0[ShortcutAction::Next as usize] = "n".into();
    assert_eq!(
        Job::Save(bindings.clone()).run(&db).await.unwrap(),
        bindings
    );
    assert_eq!(Job::Read.run(&db).await.unwrap(), bindings);
    assert_eq!(
        Job::Save(Bindings::default()).run(&db).await.unwrap(),
        Bindings::default()
    );
}

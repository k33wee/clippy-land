use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn finish(app: &mut AppModel, failed: bool) {
    let revision = app
        .history_save_in_flight
        .expect("a save should be in flight");
    dispatch(app, Message::HistoryPersisted { revision, failed });
}

fn push_text(app: &mut AppModel, text: &str) {
    app.history.push_back(text_item(text, false));
    app.recompute_filtered_indices();
}

#[test]
fn a_change_starts_one_save_and_changes_during_it_wait_for_the_next() {
    let mut app = AppModel::default();
    assert_eq!(app.history_revision, 0);
    assert_eq!(app.history_save_in_flight, None);

    dispatch(&mut app, Message::ClipboardChanged(text_entry("first")));
    assert_eq!(app.history_revision, 1);
    assert_eq!(app.history_save_in_flight, Some(1));

    dispatch(&mut app, Message::ClipboardChanged(text_entry("second")));
    assert_eq!(app.history_revision, 2);
    assert_eq!(app.history_save_in_flight, Some(1), "one writer at a time");

    finish(&mut app, false);
    assert_eq!(app.history_saved_revision, 1);
    assert_eq!(
        app.history_save_in_flight,
        Some(2),
        "the newer change is next"
    );

    finish(&mut app, false);
    assert_eq!(app.history_saved_revision, 2);
    assert_eq!(app.history_save_in_flight, None);
    // Nothing left to save: no timer, no further work.
    dispatch(
        &mut app,
        Message::HistoryPersisted {
            revision: 2,
            failed: false,
        },
    );
    assert_eq!(app.history_save_in_flight, None);
}

#[test]
fn a_completion_that_is_not_the_save_in_flight_is_ignored() {
    let mut app = AppModel::default();
    dispatch(&mut app, Message::ClipboardChanged(text_entry("first")));

    dispatch(
        &mut app,
        Message::HistoryPersisted {
            revision: 7,
            failed: false,
        },
    );

    assert_eq!(app.history_save_in_flight, Some(1));
    assert_eq!(app.history_saved_revision, 0);
}

#[test]
fn a_failed_save_counts_as_done_until_the_history_changes_again() {
    let mut app = AppModel::default();
    dispatch(&mut app, Message::ClipboardChanged(text_entry("first")));

    finish(&mut app, true);
    assert_eq!(app.history_saved_revision, 1);
    assert_eq!(
        app.history_save_in_flight, None,
        "a broken disk must not cause a retry loop"
    );

    dispatch(&mut app, Message::ClipboardChanged(text_entry("second")));
    assert_eq!(app.history_save_in_flight, Some(2));
}

#[test]
fn clips_that_are_not_recorded_do_not_start_saves() {
    let mut app = AppModel::default();
    app.settings.private_mode = true;
    dispatch(&mut app, Message::ClipboardChanged(text_entry("secret")));
    assert_eq!(app.history_revision, 0);
    assert_eq!(app.history_save_in_flight, None);

    app.settings.private_mode = false;
    dispatch(&mut app, Message::ClipboardChanged(text_entry("same")));
    finish(&mut app, false);
    // A copy of what is already the newest entry leaves the history as is.
    dispatch(&mut app, Message::ClipboardChanged(text_entry("same")));
    assert_eq!(app.history_revision, 1);
    assert_eq!(app.history_save_in_flight, None);
}

#[test]
fn pins_removals_and_clearing_the_history_are_saved() {
    let mut app = AppModel::default();
    push_text(&mut app, "a");
    push_text(&mut app, "b");
    push_text(&mut app, "c");

    dispatch(&mut app, Message::TogglePin(0));
    assert_eq!(app.history_save_in_flight, Some(1));
    finish(&mut app, false);

    // The pin limit refuses a fourth change: nothing to save.
    app.settings.max_pinned = 1;
    dispatch(&mut app, Message::TogglePin(1));
    assert_eq!(app.history_save_in_flight, None);

    dispatch(&mut app, Message::RemoveHistory(1));
    assert_eq!(app.history_save_in_flight, Some(2));
    finish(&mut app, false);
    // Removing what is not there changes nothing.
    dispatch(&mut app, Message::RemoveHistory(9));
    assert_eq!(app.history_save_in_flight, None);

    dispatch(&mut app, Message::ClearHistory);
    assert_eq!(app.history_save_in_flight, Some(3));
    finish(&mut app, false);
    dispatch(&mut app, Message::ClearHistory);
    assert_eq!(app.history_save_in_flight, None);
    assert_eq!(app.history.len(), 1);
    assert!(app.history[0].pinned);
}

#[test]
fn activating_pin_and_remove_with_the_keyboard_is_saved_too() {
    let mut app = AppModel::default();
    push_text(&mut app, "a");
    app.hovered_index = Some(0);
    app.keyboard_focus = Some((0, FocusPart::Pin));
    dispatch(&mut app, Message::ActivateSelection);
    assert_eq!(app.history_save_in_flight, Some(1));
    finish(&mut app, false);

    app.keyboard_focus = Some((0, FocusPart::Remove));
    dispatch(&mut app, Message::ActivateSelection);
    assert!(app.history.is_empty());
    assert_eq!(app.history_save_in_flight, Some(2));
}

#[test]
fn the_first_successful_save_removes_the_manifest_of_older_versions() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("clippy-land-legacy-{unique}"));
    std::fs::create_dir_all(&dir).unwrap();
    let legacy = dir.join("pinned-history.toml");
    std::fs::write(&legacy, "schema_version = 1\n").unwrap();

    let mut app = AppModel {
        legacy_history: Some(legacy.clone()),
        ..Default::default()
    };
    dispatch(&mut app, Message::ClipboardChanged(text_entry("first")));

    finish(&mut app, true);
    assert!(legacy.exists(), "a failed save keeps the old manifest");
    assert_eq!(app.legacy_history, Some(legacy.clone()));

    dispatch(&mut app, Message::ClipboardChanged(text_entry("second")));
    finish(&mut app, false);

    assert!(!legacy.exists());
    assert!(app.legacy_history.is_none());

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn saving_can_be_requested_without_a_change() {
    // At start the history is not saved yet, like after a migration.
    let mut app = AppModel {
        history_revision: 1,
        ..Default::default()
    };
    let _ = crate::app::handlers::persistence::save_history_if_due(&mut app);
    assert_eq!(app.history_save_in_flight, Some(1));

    finish(&mut app, false);
    let _ = crate::app::handlers::persistence::save_history_if_due(&mut app);
    assert_eq!(app.history_save_in_flight, None);
}

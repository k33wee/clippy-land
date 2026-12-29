//! Saving the history between sessions.
//!
//! A change marks the history dirty and starts a save unless one is already
//! running; a change made meanwhile starts the next save when that one
//! finishes. Nothing here runs on a timer: an idle applet never wakes up for
//! this, and the work itself happens on a blocking thread.

use crate::app::history_store;
use crate::app::{AppModel, Message};
use cosmic::prelude::*;

/// Records that the history changed in a way the saved copy must reflect.
pub(super) fn history_changed(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    app.history_revision = app.history_revision.wrapping_add(1);
    save_history_if_due(app)
}

/// Starts a save of the current revision when it is not saved yet and no
/// other save is running.
pub(super) fn save_history_if_due(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    if app.history_save_in_flight.is_some() || app.history_revision == app.history_saved_revision {
        return Task::none();
    }

    let revision = app.history_revision;
    // Images are reference counted; the copy holds the text only.
    let history = app.history.clone();
    let keep_unpinned = app.settings.persist_history;
    app.history_save_in_flight = Some(revision);

    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || history_store::save(&history, keep_unpinned))
                .await
                .unwrap_or_else(|err| Err(std::io::Error::other(err.to_string())))
        },
        move |result| {
            cosmic::Action::App(Message::HistoryPersisted {
                revision,
                failed: result.is_err(),
            })
        },
    )
}

/// Handles a finished save; returns `None` for every other message.
pub(super) fn handle(
    app: &mut AppModel,
    message: &Message,
) -> Option<Task<cosmic::Action<Message>>> {
    let Message::HistoryPersisted { revision, failed } = message else {
        return None;
    };
    // Only the save the model is waiting for counts.
    if app.history_save_in_flight != Some(*revision) {
        return Some(Task::none());
    }

    app.history_save_in_flight = None;
    // Counted as saved either way: a failure is not retried until the history
    // changes again, so a broken disk cannot keep the applet busy.
    app.history_saved_revision = *revision;
    if !*failed && let Some(legacy) = app.legacy_history.take() {
        history_store::remove_pinned_only_manifest(&legacy);
    }

    Some(save_history_if_due(app))
}

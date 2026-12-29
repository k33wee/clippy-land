//! Message handlers, grouped by the part of the model they touch.

mod clipboard;
mod navigation;
mod popup;
mod preview;
mod settings;
mod shared;

use crate::app::{AppModel, Message};
use crate::services::clipboard::ClipboardEntry;
use cosmic::prelude::*;

/// Routes `message` to the handler that owns it and returns the work to run.
pub(super) fn update(app: &mut AppModel, message: Message) -> Task<cosmic::Action<Message>> {
    if let Some(task) = super::persistence::handle(app, &message) {
        return task;
    }
    if let Message::DebugHistory(slot) = message {
        if let Ok(mut slot) = slot.lock() {
            *slot = Some(history_summary(app));
        }
        return Task::none();
    }
    if let Message::OpenAboutLink(url) = message {
        return Task::perform(
            async move {
                match tokio::process::Command::new("xdg-open")
                    .arg(url)
                    .status()
                    .await
                {
                    Ok(status) if status.success() => {}
                    result => crate::log_line!("Could not open About link: {result:?}"),
                }
            },
            |_| cosmic::Action::None,
        );
    }
    if matches!(
        &message,
        Message::OpenPreview(_) | Message::ClosePreview | Message::ImagePreviewReady { .. }
    ) {
        return preview::handle(app, message).unwrap_or_else(Task::none);
    }

    // Clipboard and thumbnail messages own large buffers and are always consumed here.
    if matches!(
        &message,
        Message::ClipboardChanged(_)
            | Message::ThumbnailDecodeReady { .. }
            | Message::ThumbnailReady { .. }
    ) {
        return clipboard::handle(app, message).unwrap_or_else(Task::none);
    }

    if let Some(task) = clipboard::handle(app, message.clone()) {
        return task;
    }

    if let Some(task) = navigation::handle(app, message.clone()) {
        return task;
    }

    if let Some(task) = settings::handle(app, message.clone()) {
        return task;
    }

    if let Some(task) = popup::handle(app, message.clone()) {
        return task;
    }

    if matches!(message, Message::EscapePressed) {
        return popup::handle(app, Message::TogglePopup).unwrap_or_else(Task::none);
    }

    Task::none()
}

#[cfg(test)]
pub(super) use navigation::adjacent_focus_part;

/// Cached thumbnail handles for the entries that already carry one.
pub(super) fn warm_thumbnail_handles(app: &mut AppModel) {
    popup::warm_for_first_popup(app);
}

/// Textual snapshot of the model for the debug IPC; see `DebugService::history`.
fn history_summary(app: &AppModel) -> String {
    use std::fmt::Write as _;

    let mut summary = String::new();
    for item in &app.history {
        let pinned = u8::from(item.pinned);
        match &item.entry {
            ClipboardEntry::Text(text) => {
                let _ = writeln!(summary, "text {pinned} {}", text.replace('\n', " "));
            }
            ClipboardEntry::Image { mime, bytes, .. } => {
                let _ = writeln!(summary, "image {pinned} {mime} {}", bytes.len());
            }
        }
    }
    let popup = if app.popup.is_some() {
        "open"
    } else {
        "closed"
    };
    let _ = writeln!(summary, "popup {popup}");
    let private = if app.settings.private_mode {
        "on"
    } else {
        "off"
    };
    let _ = writeln!(summary, "private {private}");
    match app.hovered_index {
        Some(index) => {
            let _ = writeln!(summary, "hover {index}");
        }
        None => {
            let _ = writeln!(summary, "hover none");
        }
    }
    let _ = writeln!(summary, "search {}", app.search_query);
    summary
}

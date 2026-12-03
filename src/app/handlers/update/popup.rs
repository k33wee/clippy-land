//! Popup lifecycle: toggling, open confirmation, focus loss, and the paste
//! that waits for the popup to be destroyed first.

use super::shared::{schedule_missing_thumbnails, warm_thumbnail_handles};
use crate::app::model::PendingOpen;
use crate::app::{AppModel, Message};
use cosmic::prelude::*;
use std::time::Instant;

/// Handles popup lifecycle messages (open, close, focus loss); returns
/// `None` when `message` belongs to another handler.
pub(super) fn handle(
    app: &mut AppModel,
    message: Message,
) -> Option<Task<cosmic::Action<Message>>> {
    match message {
        Message::TogglePopup => Some(toggle_popup(app)),
        Message::ToggleViaIpc => Some(toggle_via_ipc(app)),
        Message::PopupOpened(id) => {
            if app.popup.as_ref() == Some(&id) {
                app.popup_controls_ready = true;
                app.note_popup_stage_marker("popup controls ready after popup open");
                app.note_popup_opened();
                return Some(schedule_missing_thumbnails(app));
            }
            Some(Task::none())
        }
        Message::PopupRedraw(id) => {
            if app.popup.as_ref() == Some(&id) {
                app.note_popup_stage_marker("first popup redraw observed");
                app.finish_popup_open_trace_on_redraw();
            }
            Some(Task::none())
        }
        Message::WindowUnfocused(id) => Some(window_unfocused(app, id)),
        Message::PopupDestroyed(id) => Some(popup_destroyed(app, id)),
        Message::PendingOpenTimeout => {
            if app.pending_open.is_some() && app.closing_popup.is_some() {
                app.closing_popup = None;
                Some(popup_destroyed_open(app))
            } else {
                Some(Task::none())
            }
        }
        Message::PopupClosed(id) => {
            if app.popup.as_ref() == Some(&id) {
                clear_popup_state(app, "popup closed before first redraw");
            }
            if let Some((pending_popup, _)) = app.pending_paste.as_ref()
                && *pending_popup == id
            {
                let (_, copy_task) = app
                    .pending_paste
                    .take()
                    .expect("the pending paste checked above is still there");
                // A newly opened popup must not receive a paste intended for
                // the app behind the old one.
                if app.popup.is_none() {
                    return Some(copy_task);
                }
            }
            Some(Task::none())
        }
        _ => None,
    }
}

pub(super) fn warm_for_first_popup(app: &mut AppModel) {
    warm_thumbnail_handles(app);
}

fn toggle_popup(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    if let Some(id) = app.popup {
        return close_popup_id(app, id, "popup toggled closed before first view");
    }
    if app.closing_popup.is_some() {
        // Opening would replace the popup; cancel a paste waiting for the old
        // one right away rather than when the new popup actually opens.
        app.pending_paste = None;
        app.pending_open = Some(PendingOpen::IconClick);
        return defer_open();
    }
    app.begin_popup_open_trace("icon-click");
    open_anchored_popup(app)
}

fn toggle_via_ipc(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    if let Some(id) = app.popup {
        return close_popup_id(app, id, "ipc toggle closed popup before first view");
    }
    if app.closing_popup.is_some() {
        app.pending_paste = None;
        app.pending_open = Some(PendingOpen::IpcToggle);
        return defer_open();
    }
    app.begin_popup_open_trace("ipc-toggle");
    let warm_started = Instant::now();
    warm_thumbnail_handles(app);
    app.note_popup_stage_duration("warm_thumbnail_handles complete", warm_started.elapsed());
    open_layer_surface_popup(app)
}

fn open_layer_surface_popup(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    crate::app::surfaces::open_layer_surface_popup(app)
}

fn open_anchored_popup(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    crate::app::surfaces::open_anchored_popup(app)
}

/// Closes the popup after an entry action when the settings ask for it. With
/// `paste_after_copy`, the copy task is held back until the backend confirms
/// the popup was destroyed, so focus can return to the application first.
pub(super) fn close_after_action(
    app: &mut AppModel,
    copy_task: Task<cosmic::Action<Message>>,
    paste_after_copy: bool,
) -> Task<cosmic::Action<Message>> {
    if app.settings.close_popup_on_action {
        if paste_after_copy && let Some(id) = app.popup {
            // Issuing destroy is not an acknowledgement. Wait for the
            // backend's PopupClosed event before starting the paste delay.
            app.pending_paste = Some((id, copy_task));
            return close_popup(app, "entry action closed popup before first redraw");
        }
        close_popup(app, "entry action closed popup before first redraw").chain(copy_task)
    } else {
        copy_task
    }
}

/// How long a toggle waits for the previous surface to be destroyed before
/// opening anyway; the backend normally reports within a frame.
const PENDING_OPEN_TIMEOUT: std::time::Duration = std::time::Duration::from_millis(250);

fn defer_open() -> Task<cosmic::Action<Message>> {
    Task::perform(
        async { tokio::time::sleep(PENDING_OPEN_TIMEOUT).await },
        |_| cosmic::Action::App(Message::PendingOpenTimeout),
    )
}

fn popup_destroyed(
    app: &mut AppModel,
    id: cosmic::iced::window::Id,
) -> Task<cosmic::Action<Message>> {
    if app.closing_popup != Some(id) {
        return Task::none();
    }
    app.closing_popup = None;
    popup_destroyed_open(app)
}

fn popup_destroyed_open(app: &mut AppModel) -> Task<cosmic::Action<Message>> {
    match app.pending_open.take() {
        Some(PendingOpen::IconClick) => toggle_popup(app),
        Some(PendingOpen::IpcToggle) => toggle_via_ipc(app),
        None => Task::none(),
    }
}

fn close_popup(app: &mut AppModel, reason: &'static str) -> Task<cosmic::Action<Message>> {
    match app.popup.take() {
        Some(id) => close_popup_id(app, id, reason),
        None => Task::none(),
    }
}

/// Destroys the surface of `id`; until the backend confirms that, a toggle
/// only records a [`PendingOpen`] instead of creating a second popup.
fn close_popup_id(
    app: &mut AppModel,
    id: cosmic::iced::window::Id,
    reason: &'static str,
) -> Task<cosmic::Action<Message>> {
    let surface = app.popup_surface.take();
    clear_popup_state(app, reason);
    app.closing_popup = Some(id);
    crate::app::surfaces::destroy_popup_surface(id, surface)
}

fn clear_popup_state(app: &mut AppModel, reason: &'static str) {
    app.popup = None;
    app.popup_surface = None;
    app.toggle_popup_placement = None;
    app.popup_controls_ready = false;
    app.search_query.clear();
    app.settings_open = false;
    app.about_open = false;
    app.settings_error = None;
    app.hovered_index = None;
    app.hovered_focus = None;
    app.keyboard_focus = None;
    app.at_scroll_bottom = false;
    app.history_viewport = None;
    app.close_preview();
    app.cancel_popup_open_trace(reason);
}

fn window_unfocused(
    app: &mut AppModel,
    id: cosmic::iced::window::Id,
) -> Task<cosmic::Action<Message>> {
    if app.popup.as_ref() == Some(&id)
        && app.popup_surface == Some(crate::app::model::PopupSurface::LayerSurface)
    {
        close_popup(app, "window lost focus before first redraw")
    } else {
        Task::none()
    }
}

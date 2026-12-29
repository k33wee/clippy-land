//! Pointer hover and keyboard navigation over the filtered history.

use super::shared::{prune_thumbnail_handles, row_has_preview};
use crate::app::model::FocusPart;
use crate::app::view::filtered_indices;
use crate::app::{AppModel, Message};

use super::super::{history, persistence, scroll};
use cosmic::prelude::*;

/// Handles pointer and keyboard navigation of the history; returns `None`
/// when `message` belongs to another handler.
pub(super) fn handle(
    app: &mut AppModel,
    message: Message,
) -> Option<Task<cosmic::Action<Message>>> {
    if app.settings_open || app.about_open {
        match message {
            Message::EscapePressed => {
                super::settings::handle(app, Message::BackToHistory);
                return Some(Task::none());
            }
            Message::KeyboardNavigateUp
            | Message::KeyboardNavigateDown
            | Message::MoveFocusLeft
            | Message::MoveFocusRight
            | Message::ActivateSelection => return Some(Task::none()),
            _ => {}
        }
    }
    if app.preview_is_open()
        && matches!(
            message,
            Message::MoveFocusLeft | Message::MoveFocusRight | Message::ActivateSelection
        )
    {
        return Some(Task::none());
    }
    match message {
        Message::HoverEntry(opt) => {
            let next_index = opt.map(|(idx, _)| idx);
            if app.hovered_index == next_index && app.hovered_focus == opt {
                return Some(Task::none());
            }

            if let Some((idx, part)) = opt {
                app.hovered_index = Some(idx);
                app.hovered_focus = Some((idx, part));
                app.keyboard_focus = None;
            } else {
                app.hovered_index = None;
                app.hovered_focus = None;
            }
            Some(Task::none())
        }
        Message::HistoryScrolled(viewport) => {
            app.at_scroll_bottom = viewport.relative_offset().y >= 0.999;
            app.history_viewport = Some(viewport);
            Some(Task::none())
        }
        Message::KeyboardNavigateUp if app.text_overlay_index.is_some() => {
            Some(scroll::scroll_text_overlay_up())
        }
        Message::KeyboardNavigateDown if app.text_overlay_index.is_some() => {
            Some(scroll::scroll_text_overlay_down())
        }
        Message::KeyboardNavigateUp if app.image_preview.is_some() => Some(Task::none()),
        Message::KeyboardNavigateDown if app.image_preview.is_some() => Some(Task::none()),
        Message::KeyboardNavigateUp => {
            let visible = filtered_indices(app);
            if visible.is_empty() {
                return Some(Task::none());
            }
            let new_idx = match app
                .hovered_index
                .and_then(|h| visible.iter().position(|&i| i == h))
            {
                Some(pos) => visible[if pos == 0 { visible.len() - 1 } else { pos - 1 }],
                None => *visible.last().unwrap(),
            };
            app.hovered_index = Some(new_idx);
            app.hovered_focus = None;
            app.keyboard_focus = Some((new_idx, FocusPart::Entry));
            app.at_scroll_bottom = false;
            Some(scroll::scroll_selection_into_view(app, new_idx))
        }
        Message::KeyboardNavigateDown => {
            let visible = filtered_indices(app);
            if visible.is_empty() {
                return Some(Task::none());
            }
            let new_idx = match app
                .hovered_index
                .and_then(|h| visible.iter().position(|&i| i == h))
            {
                Some(pos) => visible[(pos + 1) % visible.len()],
                None => visible[0],
            };
            app.hovered_index = Some(new_idx);
            app.hovered_focus = None;
            app.keyboard_focus = Some((new_idx, FocusPart::Entry));
            app.at_scroll_bottom = false;
            Some(scroll::scroll_selection_into_view(app, new_idx))
        }
        Message::MoveFocusLeft => Some(move_focus(app, false)),
        Message::MoveFocusRight => Some(move_focus(app, true)),
        Message::ActivateSelection => {
            // Started by the pin and remove actions below; a dropped task never runs.
            let mut save = Task::none();
            if let Some((idx, part)) = app.keyboard_focus {
                match part {
                    FocusPart::Entry => {
                        return Some(activate_entry(app, idx));
                    }
                    FocusPart::Preview => {
                        if row_has_preview(app, idx) {
                            return Some(super::preview::open(app, idx));
                        }
                    }
                    FocusPart::Pin => {
                        if history::toggle_pin(&mut app.history, idx, &app.settings) {
                            save = persistence::history_changed(app);
                        }
                        app.recompute_filtered_indices();
                    }
                    FocusPart::Remove => {
                        if app.history.remove(idx).is_some() {
                            save = persistence::history_changed(app);
                        }
                        prune_thumbnail_handles(app);
                        app.recompute_filtered_indices();
                    }
                }
            } else if let Some(idx) = app.hovered_index {
                return Some(activate_entry(app, idx));
            }
            Some(save)
        }
        Message::EscapePressed => {
            if app.preview_is_open() {
                app.close_preview();
                Some(Task::none())
            } else {
                None
            }
        }
        _ => None,
    }
}

fn activate_entry(app: &mut AppModel, index: usize) -> Task<cosmic::Action<Message>> {
    if app.popup.is_none() {
        return Task::none();
    }

    let paste_after_copy = app.settings.paste_on_action && app.settings.close_popup_on_action;
    let Some(item) = app.history.get(index) else {
        return Task::none();
    };

    let copy_task =
        history::copy_history_item(item, paste_after_copy, app.toplevel_tracker.clone());
    super::popup::close_after_action(app, copy_task, paste_after_copy)
}

/// Moves the keyboard focus between the entry and its actions. Right follows
/// the buttons as they are drawn, pin, preview, delete; left goes back.
fn move_focus(app: &mut AppModel, forward: bool) -> Task<cosmic::Action<Message>> {
    let Some((idx, part)) = app.keyboard_focus else {
        if let Some(hovered) = app.hovered_index {
            app.keyboard_focus = Some((hovered, FocusPart::Entry));
        }
        return Task::none();
    };
    if Some(idx) != app.hovered_index {
        if let Some(hovered) = app.hovered_index {
            app.keyboard_focus = Some((hovered, FocusPart::Entry));
        }
        return Task::none();
    }

    let has_preview = row_has_preview(app, idx);
    app.keyboard_focus = Some((idx, adjacent_focus_part(part, has_preview, forward)));
    Task::none()
}

/// The part next to `part` when leaving the entry towards the actions
/// (`forward`) or coming back from them, skipping a preview the row lacks.
#[must_use]
pub(in crate::app::handlers) fn adjacent_focus_part(
    part: FocusPart,
    has_preview: bool,
    forward: bool,
) -> FocusPart {
    let mut order = vec![FocusPart::Entry, FocusPart::Pin];
    if has_preview {
        order.push(FocusPart::Preview);
    }
    order.push(FocusPart::Remove);

    let position = order
        .iter()
        .position(|candidate| *candidate == part)
        .unwrap_or(0);
    if forward {
        order[(position + 1) % order.len()]
    } else {
        order[(position + order.len() - 1) % order.len()]
    }
}

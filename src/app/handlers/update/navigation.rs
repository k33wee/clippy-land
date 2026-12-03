//! Pointer hover and keyboard navigation over the filtered history.

use super::shared::{prune_thumbnail_handles, row_has_preview};
use crate::app::model::FocusPart;
use crate::app::view::filtered_indices;
use crate::app::{AppModel, Message, pinned_history};

use super::super::{history, scroll};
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
        Message::MoveFocusLeft => {
            if let Some((idx, part)) = app.keyboard_focus {
                if Some(idx) != app.hovered_index {
                    if let Some(h) = app.hovered_index {
                        app.keyboard_focus = Some((h, FocusPart::Entry));
                    }
                } else {
                    let has_preview = row_has_preview(app, idx);
                    let new_part = match part {
                        FocusPart::Entry => FocusPart::Remove,
                        FocusPart::Preview => FocusPart::Entry,
                        FocusPart::Pin => {
                            if has_preview {
                                FocusPart::Preview
                            } else {
                                FocusPart::Entry
                            }
                        }
                        FocusPart::Remove => FocusPart::Pin,
                    };
                    app.keyboard_focus = Some((idx, new_part));
                }
            } else if let Some(h) = app.hovered_index {
                app.keyboard_focus = Some((h, FocusPart::Entry));
            }
            Some(Task::none())
        }
        Message::MoveFocusRight => {
            if let Some((idx, part)) = app.keyboard_focus {
                if Some(idx) != app.hovered_index {
                    if let Some(h) = app.hovered_index {
                        app.keyboard_focus = Some((h, FocusPart::Entry));
                    }
                } else {
                    let has_preview = row_has_preview(app, idx);
                    let new_part = match part {
                        FocusPart::Entry => {
                            if has_preview {
                                FocusPart::Preview
                            } else {
                                FocusPart::Pin
                            }
                        }
                        FocusPart::Preview => FocusPart::Pin,
                        FocusPart::Pin => FocusPart::Remove,
                        FocusPart::Remove => FocusPart::Entry,
                    };
                    app.keyboard_focus = Some((idx, new_part));
                }
            } else if let Some(h) = app.hovered_index {
                app.keyboard_focus = Some((h, FocusPart::Entry));
            }
            Some(Task::none())
        }
        Message::ActivateSelection => {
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
                            pinned_history::save(&app.history);
                        }
                        app.recompute_filtered_indices();
                    }
                    FocusPart::Remove => {
                        let removed_pinned =
                            app.history.remove(idx).is_some_and(|item| item.pinned);
                        prune_thumbnail_handles(app);
                        app.recompute_filtered_indices();
                        if removed_pinned {
                            pinned_history::save(&app.history);
                        }
                    }
                }
            } else if let Some(idx) = app.hovered_index {
                return Some(activate_entry(app, idx));
            }
            Some(Task::none())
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

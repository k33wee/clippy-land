//! Clipboard-change ingestion, thumbnail decoding, and history editing.

use super::shared::{
    cache_thumbnail_handle, decode_image_dimensions, decode_thumbnail, prune_thumbnail_handles,
    schedule_missing_thumbnails, schedule_missing_thumbnails_after_clipboard_change,
};
use crate::app::model::HistoryItem;
use crate::app::{AppModel, Message};
use crate::services::clipboard::ClipboardEntry;
use cosmic::iced::widget::image::Handle as ImageHandle;
use cosmic::prelude::*;

use super::super::{history, persistence};

/// Handles clipboard, thumbnail, and history-editing messages; returns
/// `None` when `message` belongs to another handler.
pub(super) fn handle(
    app: &mut AppModel,
    message: Message,
) -> Option<Task<cosmic::Action<Message>>> {
    match message {
        Message::ClipboardChanged(entry) => {
            // Checked when the entry arrives rather than when its transfer
            // started, so a copy that was still being read when private mode
            // was switched on is left out as well.
            if app.settings.private_mode {
                return Some(Task::none());
            }

            // A transfer started before the switch changed may still complete.
            if !app.settings.capture_images && matches!(entry, ClipboardEntry::Image { .. }) {
                return Some(Task::none());
            }

            if app
                .history
                .front()
                .is_some_and(|it: &HistoryItem| it.entry == entry)
            {
                return Some(Task::none());
            }

            if let ClipboardEntry::Text(text) = &entry
                && history::should_ignore_clipboard_entry(text)
            {
                return Some(Task::none());
            }

            cache_thumbnail_handle(app, &entry);

            let pinned = app
                .history
                .iter()
                .position(|it| it.entry == entry)
                .and_then(|idx| app.history.remove(idx))
                .is_some_and(|it| it.pinned);

            history::insert_after_pins(&mut app.history, HistoryItem { entry, pinned });
            history::trim_history(&mut app.history, &app.settings);
            prune_thumbnail_handles(app);
            app.close_preview();
            app.recompute_filtered_indices();
            let save = persistence::history_changed(app);

            if app.popup.is_some() {
                Some(schedule_missing_thumbnails_after_clipboard_change(app).chain(save))
            } else {
                Some(save)
            }
        }
        Message::ThumbnailReady {
            hash,
            bytes_len,
            thumbnail,
        } => {
            let key = (hash, bytes_len);
            app.pending_thumbnails.remove(&key);

            let Some(item) = app.history.iter_mut().find(|item| match &item.entry {
                ClipboardEntry::Image { bytes, hash, .. } => (*hash, bytes.len()) == key,
                ClipboardEntry::Text(_) => false,
            }) else {
                return Some(schedule_missing_thumbnails(app));
            };
            let Some(thumbnail) = thumbnail else {
                app.failed_thumbnails.insert(key);
                app.image_dimensions.entry(key).or_insert(None);
                return Some(schedule_missing_thumbnails(app));
            };
            app.image_dimensions
                .insert(key, Some(thumbnail.source_dimensions));

            if let ClipboardEntry::Image { thumbnail_png, .. } = &mut item.entry {
                *thumbnail_png = Some(thumbnail.png);
            }
            app.thumbnail_handles.insert(
                key,
                ImageHandle::from_rgba(thumbnail.width, thumbnail.height, thumbnail.rgba),
            );
            // The thumbnail is saved beside its image, for the next start.
            let save = persistence::history_changed(app);
            Some(if app.popup.is_some() {
                schedule_missing_thumbnails(app).chain(save)
            } else {
                save
            })
        }
        Message::ThumbnailDecodeReady {
            hash,
            bytes_len,
            generation,
        } => {
            let key = (hash, bytes_len);
            if generation != app.thumbnail_schedule_generation {
                return Some(Task::none());
            }
            if app.popup.is_none() || !app.popup_controls_ready {
                app.pending_thumbnails.remove(&key);
                return Some(Task::none());
            }

            let Some((mime, bytes, needs_thumbnail)) =
                app.history.iter().find_map(|item| match &item.entry {
                    ClipboardEntry::Image {
                        mime,
                        bytes,
                        hash,
                        thumbnail_png,
                    } if (*hash, bytes.len()) == key => Some((
                        mime.clone(),
                        bytes.clone(),
                        thumbnail_png.is_none()
                            && !app.thumbnail_handles.contains_key(&key)
                            && !app.failed_thumbnails.contains(&key),
                    )),
                    _ => None,
                })
            else {
                app.pending_thumbnails.remove(&key);
                return Some(schedule_missing_thumbnails(app));
            };

            Some(if needs_thumbnail {
                decode_thumbnail(mime, bytes, key)
            } else {
                decode_image_dimensions(mime, bytes, key)
            })
        }
        Message::ImageDimensionsReady { key, dimensions } => {
            app.pending_thumbnails.remove(&key);
            if app.history.iter().any(|item| matches!(&item.entry, ClipboardEntry::Image { bytes, hash, .. } if (*hash, bytes.len()) == key)) {
                app.image_dimensions.insert(key, dimensions);
            }
            Some(schedule_missing_thumbnails(app))
        }
        Message::TogglePin(index) => {
            let task = if history::toggle_pin(&mut app.history, index, &app.settings) {
                persistence::history_changed(app)
            } else {
                Task::none()
            };
            app.close_preview();
            app.recompute_filtered_indices();
            Some(task)
        }
        Message::CopyFromHistory(index) => {
            if app.popup.is_none() {
                return Some(Task::none());
            }

            let paste_after_copy =
                app.settings.paste_on_action && app.settings.close_popup_on_action;
            if let Some(item) = app.history.get(index) {
                let copy_task = history::copy_history_item(
                    item,
                    paste_after_copy,
                    app.toplevel_tracker.clone(),
                );
                return Some(super::popup::close_after_action(
                    app,
                    copy_task,
                    paste_after_copy,
                ));
            }
            Some(Task::none())
        }
        Message::RemoveHistory(index) => {
            let removed = app.history.remove(index).is_some();
            prune_thumbnail_handles(app);
            app.close_preview();
            app.recompute_filtered_indices();
            Some(if removed {
                persistence::history_changed(app)
            } else {
                Task::none()
            })
        }
        Message::ClearHistory => {
            let before = app.history.len();
            app.history.retain(|item| item.pinned);
            prune_thumbnail_handles(app);
            app.close_preview();
            app.recompute_filtered_indices();
            Some(if app.history.len() != before {
                persistence::history_changed(app)
            } else {
                Task::none()
            })
        }
        Message::SearchChanged(query) => {
            app.search_query = query;
            app.recompute_filtered_indices();
            app.close_preview();
            app.hovered_index = None;
            app.hovered_focus = None;
            app.keyboard_focus = None;
            Some(Task::none())
        }
        _ => None,
    }
}

//! Helpers shared by the update handlers: thumbnail caches and settings parsing.

use crate::app::AppModel;
use crate::app::view::summary::text_overlay_available;
use crate::services::clipboard::ClipboardEntry;
use cosmic::iced::widget::image::Handle as ImageHandle;
use cosmic::prelude::*;

const THUMBNAIL_DECODE_DELAY: tokio::time::Duration = tokio::time::Duration::from_millis(350);

/// Caches the decoded handle of an image entry that already carries a
/// thumbnail, so the first popup can show it without decoding.
pub(super) fn cache_thumbnail_handle(app: &mut AppModel, entry: &ClipboardEntry) {
    let ClipboardEntry::Image {
        bytes,
        hash,
        thumbnail_png: Some(thumbnail_png),
        ..
    } = entry
    else {
        return;
    };

    app.thumbnail_handles
        .entry((*hash, bytes.len()))
        .or_insert_with(|| ImageHandle::from_bytes(thumbnail_png.clone()));
}

/// Drops every thumbnail-related cache entry whose image left the history.
pub(super) fn prune_thumbnail_handles(app: &mut AppModel) {
    let live: std::collections::HashSet<_> = app
        .history
        .iter()
        .filter_map(|item| match &item.entry {
            ClipboardEntry::Image { bytes, hash, .. } => Some((*hash, bytes.len())),
            ClipboardEntry::Text(_) => None,
        })
        .collect();
    app.thumbnail_handles.retain(|key, _| live.contains(key));
    app.image_dimensions.retain(|key, _| live.contains(key));
    app.failed_thumbnails.retain(|key| live.contains(key));
}

/// Caches handles for all persisted thumbnails before the popup opens.
pub(super) fn warm_thumbnail_handles(app: &mut AppModel) {
    for item in &app.history {
        if let ClipboardEntry::Image {
            bytes,
            hash,
            thumbnail_png: Some(png),
            ..
        } = &item.entry
        {
            app.thumbnail_handles
                .entry((*hash, bytes.len()))
                .or_insert_with(|| ImageHandle::from_bytes(png.clone()));
        }
    }
}

/// Starts decoding the next image still lacking dimensions or a thumbnail,
/// but only while the popup is open.
pub(super) fn schedule_missing_thumbnails(
    app: &mut AppModel,
) -> Task<cosmic::Action<crate::app::Message>> {
    schedule_missing_thumbnails_after(app, tokio::time::Duration::ZERO)
}

/// Like [`schedule_missing_thumbnails`], debounced after a clipboard change
/// and cancelling work scheduled before the change.
pub(super) fn schedule_missing_thumbnails_after_clipboard_change(
    app: &mut AppModel,
) -> Task<cosmic::Action<crate::app::Message>> {
    app.thumbnail_schedule_generation = app.thumbnail_schedule_generation.wrapping_add(1);
    app.pending_thumbnails.clear();
    schedule_missing_thumbnails_after(app, THUMBNAIL_DECODE_DELAY)
}

fn schedule_missing_thumbnails_after(
    app: &mut AppModel,
    delay: tokio::time::Duration,
) -> Task<cosmic::Action<crate::app::Message>> {
    if app.popup.is_none() || !app.popup_controls_ready {
        return Task::none();
    }
    if !app.pending_thumbnails.is_empty() {
        return Task::none();
    }

    for item in &app.history {
        let ClipboardEntry::Image {
            bytes,
            hash,
            thumbnail_png,
            ..
        } = &item.entry
        else {
            continue;
        };

        let key = (*hash, bytes.len());
        if app.image_dimensions.contains_key(&key)
            && (thumbnail_png.is_some()
                || app.thumbnail_handles.contains_key(&key)
                || app.failed_thumbnails.contains(&key))
        {
            continue;
        }
        app.pending_thumbnails.insert(key);
        let generation = app.thumbnail_schedule_generation;
        return Task::perform(
            async move {
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
            },
            move |_| {
                cosmic::Action::App(crate::app::Message::ThumbnailDecodeReady {
                    hash: key.0,
                    bytes_len: key.1,
                    generation,
                })
            },
        );
    }

    Task::none()
}

/// Decodes the thumbnail of the image identified by `key` off the UI thread.
pub(super) fn decode_thumbnail(
    mime: String,
    bytes: bytes::Bytes,
    key: (u64, usize),
) -> Task<cosmic::Action<crate::app::Message>> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                crate::services::clipboard::make_thumbnail(&mime, &bytes)
            })
            .await
            .unwrap_or(None)
        },
        move |thumbnail| {
            cosmic::Action::App(crate::app::Message::ThumbnailReady {
                hash: key.0,
                bytes_len: key.1,
                thumbnail,
            })
        },
    )
}

/// Reads the dimensions of the image identified by `key` off the UI thread.
pub(super) fn decode_image_dimensions(
    mime: String,
    bytes: bytes::Bytes,
    key: (u64, usize),
) -> Task<cosmic::Action<crate::app::Message>> {
    Task::perform(
        async move {
            tokio::task::spawn_blocking(move || {
                crate::services::clipboard::image_dimensions(&mime, &bytes)
            })
            .await
            .unwrap_or(None)
        },
        move |dimensions| {
            cosmic::Action::App(crate::app::Message::ImageDimensionsReady { key, dimensions })
        },
    )
}

/// Whether the history row at `idx` offers a text or image preview.
#[must_use]
pub(super) fn row_has_preview(app: &AppModel, idx: usize) -> bool {
    app.history
        .get(idx)
        .map(|item| match &item.entry {
            ClipboardEntry::Text(text) => text_overlay_available(text),
            ClipboardEntry::Image { .. } => true,
        })
        .unwrap_or(false)
}

/// Parse failures shared by numeric settings fields; the UI maps these to
/// Fluent messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FieldError {
    /// The field was blank.
    Required,
    /// The field did not hold a whole number.
    NotAnInteger,
}

impl FieldError {
    /// Localized message describing the failure.
    #[must_use]
    pub(super) fn message(self) -> String {
        match self {
            Self::Required => crate::fl!("error-field-required"),
            Self::NotAnInteger => crate::fl!("error-field-integer"),
        }
    }
}

/// Parses a whole number from a settings text field, ignoring surrounding
/// whitespace.
pub(super) fn parse_usize_field(input: &str) -> Result<usize, FieldError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(FieldError::Required);
    }
    trimmed
        .parse::<usize>()
        .map_err(|_| FieldError::NotAnInteger)
}

/// Parses a 32-bit whole number; see [`parse_usize_field`].
pub(super) fn parse_u32_field(input: &str) -> Result<u32, FieldError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(FieldError::Required);
    }
    trimmed.parse::<u32>().map_err(|_| FieldError::NotAnInteger)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::model::HistoryItem;
    use crate::services::clipboard::ClipboardEntry;

    fn push_text(app: &mut AppModel, text: &str) {
        app.history.push_back(HistoryItem {
            entry: ClipboardEntry::Text(text.to_string()),
            pinned: false,
        });
    }

    fn push_image(app: &mut AppModel, hash: u64, thumbnail_png: Option<Vec<u8>>) {
        app.history.push_back(HistoryItem {
            entry: ClipboardEntry::Image {
                mime: "image/png".to_string(),
                bytes: vec![1, 2, 3, 4].into(),
                hash,
                thumbnail_png: thumbnail_png.map(Into::into),
            },
            pinned: false,
        });
    }

    #[test]
    fn parse_numeric_fields_reject_blank_then_non_numeric_input() {
        assert_eq!(parse_usize_field("   "), Err(FieldError::Required));
        assert_eq!(parse_u32_field(""), Err(FieldError::Required));
        assert_eq!(parse_usize_field("twelve"), Err(FieldError::NotAnInteger));
        assert_eq!(parse_usize_field("-1"), Err(FieldError::NotAnInteger));
        assert_eq!(parse_u32_field("4.5"), Err(FieldError::NotAnInteger));
        assert_eq!(
            parse_usize_field("18446744073709551616"),
            Err(FieldError::NotAnInteger)
        );
    }

    #[test]
    fn parse_numeric_fields_accept_trimmed_values() {
        assert_eq!(parse_usize_field(" 42 "), Ok(42));
        assert_eq!(parse_u32_field("\t1920\n"), Ok(1920));
        assert_eq!(parse_usize_field("0"), Ok(0));
    }

    #[test]
    fn field_error_messages_are_distinct_non_empty_strings() {
        assert!(!FieldError::Required.message().is_empty());
        assert!(!FieldError::NotAnInteger.message().is_empty());
        assert_ne!(
            FieldError::Required.message(),
            FieldError::NotAnInteger.message()
        );
    }

    #[test]
    fn cache_thumbnail_handle_only_caches_images_that_already_have_a_thumbnail() {
        let mut app = AppModel::default();
        let text = ClipboardEntry::Text("text".to_string());
        let without_thumbnail = ClipboardEntry::Image {
            mime: "image/png".to_string(),
            bytes: vec![1, 2, 3, 4].into(),
            hash: 1,
            thumbnail_png: None,
        };
        let with_thumbnail = ClipboardEntry::Image {
            mime: "image/png".to_string(),
            bytes: vec![1, 2, 3, 4].into(),
            hash: 2,
            thumbnail_png: Some(vec![1, 2, 3].into()),
        };

        cache_thumbnail_handle(&mut app, &text);
        cache_thumbnail_handle(&mut app, &without_thumbnail);
        assert!(app.thumbnail_handles.is_empty());

        cache_thumbnail_handle(&mut app, &with_thumbnail);
        assert!(app.thumbnail_handles.contains_key(&(2, 4)));
    }

    #[test]
    fn prune_thumbnail_handles_drops_every_cache_entry_for_removed_images() {
        let mut app = AppModel::default();
        push_image(&mut app, 1, Some(vec![1]));
        app.thumbnail_handles
            .insert((1, 4), ImageHandle::from_bytes(vec![1]));
        app.thumbnail_handles
            .insert((2, 4), ImageHandle::from_bytes(vec![2]));
        app.image_dimensions.insert((1, 4), Some((10, 10)));
        app.image_dimensions.insert((2, 4), Some((20, 20)));
        app.image_dimensions.insert((3, 4), None);
        app.failed_thumbnails.insert((1, 4));
        app.failed_thumbnails.insert((2, 4));

        prune_thumbnail_handles(&mut app);

        assert_eq!(
            app.thumbnail_handles.keys().copied().collect::<Vec<_>>(),
            vec![(1, 4)]
        );
        assert_eq!(
            app.image_dimensions.keys().copied().collect::<Vec<_>>(),
            vec![(1, 4)]
        );
        assert_eq!(app.image_dimensions.get(&(1, 4)), Some(&Some((10, 10))));
        assert_eq!(
            app.failed_thumbnails.iter().copied().collect::<Vec<_>>(),
            vec![(1, 4)]
        );
    }

    #[test]
    fn warm_thumbnail_handles_populates_cache_without_overwriting_existing_handles() {
        let mut app = AppModel::default();
        push_image(&mut app, 5, Some(vec![9, 9]));
        push_text(&mut app, "no thumbnail");
        app.thumbnail_handles
            .insert((5, 4), ImageHandle::from_bytes(vec![7]));

        warm_thumbnail_handles(&mut app);

        assert_eq!(app.thumbnail_handles.len(), 1);
        assert!(app.thumbnail_handles.contains_key(&(5, 4)));
    }

    #[test]
    fn row_has_preview_follows_text_overlay_rules_and_always_allows_images() {
        let mut app = AppModel::default();
        push_text(&mut app, "short");
        push_image(&mut app, 0, None);

        assert!(!row_has_preview(&app, 0));
        assert!(row_has_preview(&app, 1));
        assert!(!row_has_preview(&app, 2));
    }
}

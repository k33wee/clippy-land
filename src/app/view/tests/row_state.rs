use super::*;

#[test]
fn row_render_state_text_snapshot_keeps_only_needed_summaries() {
    let mut app = AppModel::default();
    let long_text = "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz";
    push_text(&mut app, long_text);

    let state = RowRenderState::from_app(&app, 0, &app.history[0]);

    match state.content {
        RowContent::Text {
            collapsed_summary,
            expanded_summary,
            overlay_available,
        } => {
            assert_eq!(collapsed_summary, summarize_one_line(long_text));
            assert_eq!(
                expanded_summary,
                summarize_one_line_with_limit(long_text, 300)
            );
            assert!(overlay_available);
        }
        RowContent::Image { .. } => panic!("expected text row snapshot"),
    }
}

#[test]
fn row_render_state_image_snapshot_keeps_lightweight_metadata_and_handle() {
    let mut app = AppModel::default();
    let thumbnail = vec![1, 2, 3, 4];
    app.history.push_back(HistoryItem {
        entry: ClipboardEntry::Image {
            mime: "image/png".into(),
            bytes: vec![7; 4096].into(),
            hash: 42,
            thumbnail_png: Some(thumbnail.clone().into()),
        },
        pinned: true,
    });
    app.thumbnail_handles
        .insert((42, 4096), ImageHandle::from_bytes(thumbnail));
    app.image_dimensions.insert((42, 4096), Some((1920, 1080)));

    let state = RowRenderState::from_app(&app, 0, &app.history[0]);

    match state.content {
        RowContent::Image {
            mime,
            bytes_len,
            content_hash,
            thumbnail_handle,
            dimensions,
        } => {
            assert_eq!(mime, "image/png");
            assert_eq!(bytes_len, 4096);
            assert_eq!(dimensions, Some((1920, 1080)));
            assert_eq!(content_hash, 42);
            assert!(thumbnail_handle.is_some());
            assert!(state.pinned);
        }
        RowContent::Text { .. } => panic!("expected image row snapshot"),
    }
}

#[test]
fn row_render_state_image_snapshot_without_cached_handle_keeps_none() {
    let mut app = AppModel::default();
    app.history.push_back(HistoryItem {
        entry: ClipboardEntry::Image {
            mime: "image/png".into(),
            bytes: vec![7; 4096].into(),
            hash: 777,
            thumbnail_png: Some(vec![1, 2, 3, 4].into()),
        },
        pinned: false,
    });

    let state = RowRenderState::from_app(&app, 0, &app.history[0]);

    match state.content {
        RowContent::Image {
            thumbnail_handle, ..
        } => {
            assert!(thumbnail_handle.is_none());
        }
        RowContent::Text { .. } => panic!("expected image row snapshot"),
    }
}

fn hash_of(state: &RowRenderState) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    state.hash(&mut hasher);
    hasher.finish()
}

#[test]
fn row_render_state_reports_hover_and_focus_only_for_its_own_row() {
    let mut app = AppModel::default();
    push_text(&mut app, "first");
    push_text(&mut app, "second");
    app.hovered_index = Some(1);
    app.keyboard_focus = Some((1, crate::app::model::FocusPart::Pin));
    app.hovered_focus = Some((0, crate::app::model::FocusPart::Remove));

    let first = RowRenderState::from_app(&app, 0, &app.history[0]);
    let second = RowRenderState::from_app(&app, 1, &app.history[1]);

    assert_eq!(first.idx, 0);
    assert!(!first.row_is_hovered);
    assert_eq!(first.row_keyboard_focus, None);
    assert_eq!(
        first.hovered_focus,
        Some(crate::app::model::FocusPart::Remove)
    );
    assert!(second.row_is_hovered);
    assert_eq!(
        second.row_keyboard_focus,
        Some(crate::app::model::FocusPart::Pin)
    );
    assert_eq!(second.hovered_focus, None);
}

#[test]
fn row_render_state_marks_text_overlay_and_image_preview_rows_as_open() {
    let mut app = AppModel::default();
    push_text(
        &mut app,
        "long enough text to offer a text overlay preview for the user",
    );
    push_image(&mut app, "image/png");
    app.text_overlay_index = Some(0);

    let text_row = RowRenderState::from_app(&app, 0, &app.history[0]);
    let image_row = RowRenderState::from_app(&app, 1, &app.history[1]);
    assert!(text_row.preview_open);
    assert!(!image_row.preview_open);

    app.text_overlay_index = None;
    app.image_preview = Some(crate::app::model::ImagePreview {
        key: (0, 0),
        generation: 0,
        handle: None,
        failed: false,
    });
    let image_row = RowRenderState::from_app(&app, 1, &app.history[1]);
    let text_row = RowRenderState::from_app(&app, 0, &app.history[0]);
    assert!(image_row.preview_open);
    assert!(!text_row.preview_open);
}

#[test]
fn row_render_state_hash_tracks_visible_row_state_and_content() {
    let mut app = AppModel::default();
    push_text(&mut app, "stable");

    let base = RowRenderState::from_app(&app, 0, &app.history[0]);
    let same = RowRenderState::from_app(&app, 0, &app.history[0]);
    assert_eq!(hash_of(&base), hash_of(&same));

    app.hovered_index = Some(0);
    let hovered = RowRenderState::from_app(&app, 0, &app.history[0]);
    assert_ne!(hash_of(&base), hash_of(&hovered));

    app.hovered_index = None;
    if let ClipboardEntry::Text(text) = &mut app.history[0].entry {
        *text = "changed".to_string();
    }
    let changed = RowRenderState::from_app(&app, 0, &app.history[0]);
    assert_ne!(hash_of(&base), hash_of(&changed));
}

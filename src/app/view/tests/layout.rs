use super::*;
use crate::app::model::{FocusPart, PopupSurface};
use crate::app::view::row::{IMAGE_ROW_HEIGHT, history_row};
use cosmic::iced::advanced::{layout, widget::Tree};
use cosmic::iced::{Font, Size, window::Id};
use cosmic::prelude::*;

fn layout_element(
    mut element: Element<'_, crate::app::Message>,
    width: f32,
    height: f32,
) -> layout::Node {
    let renderer = cosmic::Renderer::new(Font::default(), 14.0.into());
    let mut tree = Tree::new(element.as_widget());
    element.as_widget_mut().layout(
        &mut tree,
        &renderer,
        &layout::Limits::new(Size::ZERO, Size::new(width, height)),
    )
}

// Anchored popups add an autosize wrapper around the same content column.
fn popup_content(mut node: &layout::Node) -> &layout::Node {
    while node.children().len() == 1 {
        node = &node.children()[0];
    }
    node
}

fn popup_app(mode: &str, surface: PopupSurface, width: u32, height: u32) -> AppModel {
    let mut app = AppModel::default();
    app.popup = Some(Id::unique());
    app.popup_surface = Some(surface);
    app.popup_controls_ready = mode != "opening";
    app.toggle_popup_placement = Some(
        crate::app::surfaces::TogglePopupPlacement::NearFocusedWindow {
            rect: crate::services::toplevel::WindowRect {
                x: 0,
                y: 0,
                width: width as i32,
                height: height as i32,
            },
            right_margin: 0,
        },
    );
    if mode != "empty" {
        for _ in 0..40 {
            push_text(&mut app, "A clipboard entry\nWith a full-text preview");
        }
    }
    app.settings_open = mode == "settings";
    app.about_open = mode == "about";
    app.settings_draft = crate::app::model::SettingsDraft::from_settings(&app.settings);
    app.text_overlay_index = (mode == "preview").then_some(0);
    if mode == "image-preview" {
        app.image_preview = Some(crate::app::model::ImagePreview {
            key: (0, 0),
            generation: 1,
            handle: Some(ImageHandle::from_rgba(2, 2, vec![127; 16])),
            failed: false,
        });
    }
    if mode == "search" {
        app.search_query = "no matching entry".into();
    }
    app.recompute_filtered_indices();
    app
}

fn push_pinned_text(app: &mut AppModel, text: &str, pinned: bool) {
    app.history.push_back(HistoryItem {
        entry: ClipboardEntry::Text(text.to_string()),
        pinned,
    });
}

/// A point as the translation that moves a child rectangle to its parent.
fn offset(point: cosmic::iced::Point) -> cosmic::iced::Vector {
    cosmic::iced::Vector::new(point.x, point.y)
}

/// Height of a text row showing `lines` of its excerpt.
fn text_row_height(lines: u32) -> f32 {
    21.0 * lines as f32 + 16.0
}

#[test]
fn text_rows_take_the_height_of_their_excerpt_and_images_keep_theirs() {
    let mut app = AppModel::default();
    push_text(&mut app, "Short text");
    push_text(
        &mut app,
        "Two lines of text that do not fit on a single line at this width",
    );
    push_text(&mut app, &"Long Unicode text 日本語 🦀 ".repeat(20));
    push_text(&mut app, &"語".repeat(200));
    push_text(&mut app, "First line\nSecond line\nThird line");
    push_image(&mut app, "image/png");

    for width in [240.0, 328.0, 520.0] {
        let height = |idx: usize| {
            layout_element(
                history_row(RowRenderState::from_app(&app, idx, &app.history[idx])),
                width,
                400.0,
            )
            .bounds()
            .height
        };
        // A short entry is a single line, whatever the width.
        assert!((height(0) - text_row_height(1)).abs() < 1.0, "{width}");
        // A mid-length entry uses between one and four lines.
        assert!(
            text_row_height(1) - 1.0 <= height(1) && height(1) <= text_row_height(4) + 1.0,
            "{width}: {}",
            height(1)
        );
        // Long excerpts stop at four lines; the preview shows the rest.
        for idx in [2, 3] {
            assert!(
                (height(idx) - text_row_height(4)).abs() < 1.0,
                "{width}: {idx}"
            );
        }
        // Three short lines may share a line on a wide row, but never need more.
        assert!(
            text_row_height(1) - 1.0 <= height(4) && height(4) <= text_row_height(3) + 1.0,
            "{width}: {}",
            height(4)
        );
        assert!((height(5) - IMAGE_ROW_HEIGHT).abs() < 1.0, "{width}");
    }
}

#[test]
fn rows_keep_their_height_on_hover_keyboard_focus_and_while_previewed() {
    let mut app = AppModel::default();
    push_text(&mut app, "Short text");
    push_text(&mut app, "First line\nSecond line\nThird line");
    push_image(&mut app, "image/png");
    app.thumbnail_handles
        .insert((0, 0), ImageHandle::from_rgba(2, 2, vec![127; 16]));
    for width in [240.0, 320.0, 520.0] {
        for idx in 0..app.history.len() {
            let mut heights = Vec::new();
            for (hovered, keyboard_focus, preview_open) in [
                (None, None, false),
                (Some(idx), None, false),
                (None, Some((idx, FocusPart::Pin)), false),
                (None, Some((idx, FocusPart::Entry)), false),
                (Some(idx), None, true),
            ] {
                app.hovered_index = hovered;
                app.keyboard_focus = keyboard_focus;
                app.text_overlay_index = (preview_open && idx == 1).then_some(idx);
                app.image_preview =
                    (preview_open && idx == 2).then(|| crate::app::model::ImagePreview {
                        key: (0, 0),
                        generation: 1,
                        handle: None,
                        failed: false,
                    });
                let node = layout_element(
                    history_row(RowRenderState::from_app(&app, idx, &app.history[idx])),
                    width,
                    400.0,
                );
                heights.push(node.bounds().height);
            }
            assert!(
                heights
                    .windows(2)
                    .all(|pair| (pair[0] - pair[1]).abs() < 0.001),
                "{width}: row {idx} changed height: {heights:?}"
            );
        }
    }
}

#[test]
fn reference_layout_keeps_navigation_on_top_and_puts_clear_beside_the_search() {
    for (surface, width, height) in [
        (PopupSurface::LayerSurface, 360, 580),
        (PopupSurface::LayerSurface, 560, 580),
        (PopupSurface::AnchoredPopup, 360, 1000),
    ] {
        let app = popup_app("history", surface, width, height);
        let node = layout_element(
            super::super::view_window(&app, app.popup.unwrap()),
            width as f32,
            height as f32,
        );
        let content = popup_content(&node);
        assert_eq!(
            content.children().len(),
            3,
            "header, search row with Clear, list; no separate Clear strip"
        );
        let header = &content.children()[0];
        assert_eq!(header.children().len(), 4);
        for index in [0, 2, 3] {
            let target = &header.children()[index];
            assert_eq!(target.bounds().size(), Size::new(32.0, 32.0));
            let mut icon = target;
            while icon.children().len() == 1 {
                icon = &icon.children()[0];
            }
            assert_eq!(icon.bounds().size(), Size::new(14.0, 14.0));
        }
        // About and Settings stay on top, above the search.
        assert!(content.children()[1].bounds().y >= header.bounds().y + header.bounds().height);

        let search_row = &content.children()[1];
        assert_eq!(search_row.children().len(), 2, "search field and Clear");
        // Child nodes are laid out relative to their parent row.
        let origin = offset(search_row.bounds().position());
        let search = search_row.children()[0].bounds() + origin;
        let clear = search_row.children()[1].bounds() + origin;
        assert!(clear.width <= 90.0);
        assert!(
            search.width >= width as f32 - 33.0 - 96.0,
            "Clear must leave the search most of the row"
        );
        assert!(
            ((search.center_y() - clear.center_y()).abs()) < 1.0,
            "one line"
        );
        let row_right = search_row.bounds().x + search_row.bounds().width;
        assert!(
            (clear.x + clear.width - row_right).abs() < 1.0,
            "Clear ends {clear:?} inside the row ending at {row_right}"
        );
        assert!((search_row.bounds().height - search.height).abs() < 1.0);

        let list = content.children()[2].bounds();
        assert!(list.y >= search_row.bounds().y + search_row.bounds().height + 7.0);
        assert!(
            list.height >= 440.0,
            "the list gets the row the Clear strip used to take"
        );
        assert!(list.y + list.height <= content.bounds().height - 23.0);
    }
}

#[test]
fn anchored_history_keeps_reference_height_for_empty_and_short_lists() {
    for count in [0, 1, 40] {
        let mut app = popup_app("history", PopupSurface::AnchoredPopup, 360, 1000);
        app.history.truncate(count);
        app.recompute_filtered_indices();
        let node = layout_element(
            super::super::view_window(&app, app.popup.unwrap()),
            360.0,
            1000.0,
        );
        assert!(
            (node.bounds().height - 580.0).abs() < 1.0,
            "{count} entries"
        );
    }
}

#[test]
fn clear_visibility_never_moves_the_search_or_list() {
    let mut geometry = None;
    for mode in [
        "history",
        "search",
        "preview",
        "image-preview",
        "empty",
        "opening",
    ] {
        let app = popup_app(mode, PopupSurface::LayerSurface, 360, 580);
        let node = layout_element(
            super::super::view_window(&app, app.popup.unwrap()),
            360.0,
            580.0,
        );
        let content = popup_content(&node);
        assert_eq!(content.children().len(), 3);
        let search_row = &content.children()[1];
        assert_eq!(
            search_row.children().len(),
            if mode == "history" { 2 } else { 1 },
            "{mode}"
        );
        let actual = (
            search_row.bounds().y,
            search_row.bounds().height,
            content.children()[2].bounds().y,
        );
        if let Some(expected) = geometry {
            assert_eq!(actual, expected, "{mode}");
        } else {
            geometry = Some(actual);
        }
    }
}

#[test]
fn entries_are_spaced_cards_with_their_actions_in_pin_preview_delete_order() {
    let mut app = popup_app("history", PopupSurface::LayerSurface, 360, 580);
    app.history.clear();
    push_text(&mut app, "short");
    push_text(
        &mut app,
        "First line\nsecond line, long enough to be previewed in full",
    );
    push_image(&mut app, "image/png");
    app.recompute_filtered_indices();
    let node = layout_element(
        super::super::view_window(&app, app.popup.unwrap()),
        360.0,
        580.0,
    );
    let content = popup_content(&node);
    let list = &content.children()[2];
    // scrollable -> column of cards
    let column = &list.children()[0].children()[0].children()[0];
    let cards: Vec<_> = column.children().iter().collect();
    assert_eq!(cards.len(), 3);
    for pair in cards.windows(2) {
        let gap = pair[1].bounds().y - (pair[0].bounds().y + pair[0].bounds().height);
        assert!((gap - 4.0).abs() < 0.5, "cards are {gap} px apart");
    }

    let mut slots = None;
    for (idx, card) in cards.iter().enumerate() {
        let row = popup_content(card);
        let strip_box = &row.children()[1];
        let strip = &strip_box.children()[0];
        assert_eq!(
            strip.children().len(),
            3,
            "pin, preview or its slot, delete"
        );
        // Child nodes are laid out relative to their parent.
        let origin = offset(strip_box.bounds().position()) + offset(strip.bounds().position());
        let bounds: Vec<_> = strip
            .children()
            .iter()
            .map(|slot| slot.bounds() + origin)
            .collect();
        let centers: Vec<(f32, f32)> = bounds
            .iter()
            .map(|slot| (slot.center_x(), slot.center_y()))
            .collect();
        for pair in centers.windows(2) {
            assert!(pair[1].0 > pair[0].0, "left to right");
            assert!((pair[1].1 - pair[0].1).abs() < 0.5, "one line, row {idx}");
        }
        // Centered in rows of different heights, but always at the same x.
        let columns: Vec<f32> = bounds.iter().map(|slot| slot.x).collect();
        if let Some(expected) = slots.as_ref() {
            assert_eq!(
                columns, *expected,
                "row {idx} puts its buttons where the others do"
            );
        } else {
            slots = Some(columns);
        }
        // The three buttons end just inside the card, on every row.
        let last = bounds[2];
        let card_right = card.bounds().x + card.bounds().width;
        assert!(
            (last.x + last.width - card_right + 8.0).abs() < 0.5,
            "row {idx}: delete ends at {} but the card at {card_right}",
            last.x + last.width
        );
    }
}

#[test]
fn pinned_entries_are_set_apart_by_a_wider_gap() {
    let mut app = popup_app("history", PopupSurface::LayerSurface, 360, 580);
    app.history.clear();
    for pinned in [true, true, false, false] {
        push_pinned_text(&mut app, "short", pinned);
    }
    app.recompute_filtered_indices();
    let node = layout_element(
        super::super::view_window(&app, app.popup.unwrap()),
        360.0,
        580.0,
    );
    let content = popup_content(&node);
    let column = &content.children()[2].children()[0].children()[0].children()[0];
    let gap = |a: usize, b: usize| {
        column.children()[b].bounds().y
            - (column.children()[a].bounds().y + column.children()[a].bounds().height)
    };
    // The list holds four cards and the spacer between the second and third.
    assert_eq!(column.children().len(), 5);
    assert!((gap(0, 1) - 4.0).abs() < 0.5);
    assert!((gap(1, 3) - 12.0).abs() < 0.5, "between pins and the rest");
    assert!((gap(3, 4) - 4.0).abs() < 0.5);
}

#[test]
fn pages_keep_back_and_apply_visible_and_history_fits_short_surfaces() {
    for (surface, width, height) in [
        (PopupSurface::LayerSurface, 360, 580),
        (PopupSurface::LayerSurface, 560, 400),
        (PopupSurface::LayerSurface, 360, 260),
        (PopupSurface::LayerSurface, 240, 300),
        // The applet helper intentionally autosizes anchored popups using its
        // own 360×1000 limits; constrained-size cases apply to layer surfaces.
        (PopupSurface::AnchoredPopup, 360, 1000),
    ] {
        for mode in [
            "history",
            "settings",
            "about",
            "preview",
            "image-preview",
            "search",
            "empty",
        ] {
            let app = popup_app(mode, surface, width, height);
            let node = layout_element(
                super::super::view_window(&app, app.popup.unwrap()),
                width as f32,
                height as f32,
            );
            let content = popup_content(&node);
            let last = content.children().last().unwrap().bounds();
            if matches!(mode, "settings" | "about") {
                assert!(
                    last.height >= 28.0,
                    "{surface:?}, {mode}: footer controls stay usable"
                );
                let footer = content.children().last().unwrap();
                assert_eq!(
                    footer.children()[0].children().len(),
                    if mode == "settings" { 3 } else { 2 }
                );
            }
            assert!(
                last.y + last.height <= content.bounds().height,
                "{surface:?}, {mode}: content stays inside popup"
            );
            assert!(
                node.bounds().height <= height as f32,
                "{surface:?}, {mode}, {width}×{height}: actual popup height {}",
                node.bounds().height
            );
        }
    }
}

#[test]
fn url_text_and_image_badges_still_emit_copy_on_click() {
    use cosmic::iced::advanced::{Layout, Shell, clipboard};
    use cosmic::iced::{Event, Point, Rectangle, mouse};
    for image in [false, true] {
        let mut app = AppModel::default();
        if image {
            push_image(&mut app, "image/png");
            app.image_dimensions.insert((0, 0), Some((728, 389)));
            app.thumbnail_handles
                .insert((0, 0), ImageHandle::from_rgba(2, 2, vec![127; 16]));
            app.hovered_index = Some(0);
        } else {
            push_text(
                &mut app,
                "https://example.org/this-is-a-long-url-that-wraps-across-several-lines",
            );
        }
        let mut element = history_row(RowRenderState::from_app(&app, 0, &app.history[0]));
        let renderer = cosmic::Renderer::new(Font::default(), 14.0.into());
        let mut tree = Tree::new(element.as_widget());
        let node = element.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(328.0, 400.0)),
        );
        let cursor = mouse::Cursor::Available(if image {
            Point::new(24.0, 16.0)
        } else {
            Point::new(80.0, node.bounds().height / 2.0)
        });
        let mut messages = Vec::new();
        for event in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            element.as_widget_mut().update(
                &mut tree,
                &Event::Mouse(event),
                Layout::new(&node),
                cursor,
                &renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut messages),
                &Rectangle::with_size(Size::new(328.0, 400.0)),
            );
        }
        assert_eq!(
            messages
                .iter()
                .filter(|message| matches!(message, crate::app::Message::CopyFromHistory(0)))
                .count(),
            1,
            "{image}: visual wrappers must not swallow the copy action"
        );
        assert!(!messages.iter().any(|message| matches!(
            message,
            crate::app::Message::OpenPreview(_)
                | crate::app::Message::TogglePin(_)
                | crate::app::Message::RemoveHistory(_)
        )));
    }
}

#[test]
fn row_actions_do_not_copy_or_activate_when_dragged_off_target() {
    use crate::app::Message;
    use cosmic::iced::advanced::{Layout, Shell, clipboard};
    use cosmic::iced::{Event, Point, Rectangle, mouse};
    for slot in 0..3 {
        for release_inside in [true, false] {
            let mut app = AppModel::default();
            push_text(&mut app, &"Long text ".repeat(30));
            let mut element = history_row(RowRenderState::from_app(&app, 0, &app.history[0]));
            let renderer = cosmic::Renderer::new(Font::default(), 14.0.into());
            let mut tree = Tree::new(element.as_widget());
            let node = element.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(328.0, 112.0)),
            );
            let row = popup_content(&node);
            let container = &row.children()[1];
            let column = &container.children()[0];
            let target = column.children()[slot].bounds();
            let point = Point::new(
                container.bounds().x + column.bounds().x + target.center_x(),
                container.bounds().y + column.bounds().y + target.center_y(),
            );
            let release = if release_inside {
                point
            } else {
                Point::new(60.0, 56.0)
            };
            let mut messages = Vec::new();
            for (event, position) in [
                (mouse::Event::ButtonPressed(mouse::Button::Left), point),
                (mouse::Event::ButtonReleased(mouse::Button::Left), release),
            ] {
                element.as_widget_mut().update(
                    &mut tree,
                    &Event::Mouse(event),
                    Layout::new(&node),
                    mouse::Cursor::Available(position),
                    &renderer,
                    &mut clipboard::Null,
                    &mut Shell::new(&mut messages),
                    &Rectangle::with_size(Size::new(328.0, 400.0)),
                );
            }
            assert!(
                !messages
                    .iter()
                    .any(|message| matches!(message, Message::CopyFromHistory(_)))
            );
            let matching = messages
                .iter()
                .filter(|message| match slot {
                    0 => matches!(message, Message::TogglePin(0)),
                    1 => matches!(message, Message::OpenPreview(0)),
                    _ => matches!(message, Message::RemoveHistory(0)),
                })
                .count();
            assert_eq!(matching, usize::from(release_inside));
            assert_eq!(
                messages
                    .iter()
                    .filter(|message| matches!(
                        message,
                        Message::TogglePin(_) | Message::RemoveHistory(_) | Message::OpenPreview(_)
                    ))
                    .count(),
                matching
            );
        }
    }
}

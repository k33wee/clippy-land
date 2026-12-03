use super::*;
use crate::app::model::{PendingOpen, PopupSurface};

#[test]
fn popup_closed_clears_popup_and_search() {
    let mut app = AppModel::default();
    let id = cosmic::iced::window::Id::unique();
    app.popup = Some(id);
    app.popup_surface = Some(PopupSurface::AnchoredPopup);
    app.toggle_popup_placement =
        Some(crate::app::surfaces::TogglePopupPlacement::ActiveMonitorStrip);
    app.popup_controls_ready = true;
    app.search_query = "hello".into();
    app.hovered_index = Some(1);
    app.at_scroll_bottom = true;

    dispatch(&mut app, Message::PopupClosed(id));

    assert!(app.popup.is_none());
    assert!(app.popup_surface.is_none());
    assert!(app.toggle_popup_placement.is_none());
    assert!(!app.popup_controls_ready);
    assert!(app.search_query.is_empty());
    assert!(app.hovered_index.is_none());
    assert!(!app.at_scroll_bottom);
}

#[test]
fn popup_closed_ignores_mismatched_id() {
    let mut app = AppModel::default();
    let real_id = cosmic::iced::window::Id::unique();
    let other_id = cosmic::iced::window::Id::unique();
    app.popup = Some(real_id);
    app.popup_surface = Some(PopupSurface::AnchoredPopup);
    app.search_query = "query".into();

    dispatch(&mut app, Message::PopupClosed(other_id));

    assert_eq!(app.popup, Some(real_id));
    assert_eq!(app.popup_surface, Some(PopupSurface::AnchoredPopup));
    assert_eq!(app.search_query, "query");
}

#[test]
fn entry_paste_waits_for_matching_popup_close_acknowledgement() {
    let mut app = AppModel::default();
    app.settings.paste_on_action = true;
    app.settings.close_popup_on_action = true;
    app.history.push_back(text_item("deferred paste", false));
    let id = cosmic::iced::window::Id::unique();
    app.popup = Some(id);
    app.popup_surface = Some(PopupSurface::LayerSurface);

    dispatch(&mut app, Message::CopyFromHistory(0));
    assert!(app.popup.is_none());
    assert_eq!(
        app.pending_paste.as_ref().map(|(popup, _)| *popup),
        Some(id)
    );
    dispatch(
        &mut app,
        Message::PopupClosed(cosmic::iced::window::Id::unique()),
    );
    assert!(app.pending_paste.is_some());
    dispatch(&mut app, Message::PopupClosed(id));
    assert!(app.pending_paste.is_none());
}

#[test]
fn reopening_popup_cancels_paste_waiting_for_old_popup_to_close() {
    let mut app = AppModel::default();
    app.settings.paste_on_action = true;
    app.settings.close_popup_on_action = true;
    app.history
        .push_back(text_item("must not paste into the new popup", false));
    let id = cosmic::iced::window::Id::unique();
    app.popup = Some(id);
    app.popup_surface = Some(PopupSurface::LayerSurface);
    dispatch(&mut app, Message::CopyFromHistory(0));
    dispatch(&mut app, Message::ToggleViaIpc);
    assert!(
        app.pending_paste.is_none(),
        "reopening must cancel immediately, even while the toggle waits"
    );
    assert_eq!(app.pending_open, Some(PendingOpen::IpcToggle));
    assert!(
        app.popup.is_none(),
        "the old surface is still being destroyed"
    );
    dispatch(&mut app, Message::PopupClosed(id));
    assert!(app.pending_paste.is_none());
    dispatch(&mut app, Message::PopupDestroyed(id));
    let new_popup = app.popup.expect("new popup should be open");
    assert!(app.pending_open.is_none());
    dispatch(&mut app, Message::PopupClosed(id));
    assert!(app.pending_paste.is_none());
    assert_eq!(app.popup, Some(new_popup));
}

#[test]
fn toggle_waits_for_the_closing_surface_before_opening_a_new_popup() {
    let mut app = AppModel::default();
    dispatch(&mut app, Message::ToggleViaIpc);
    let first = app.popup.expect("popup should open");
    dispatch(&mut app, Message::ToggleViaIpc);
    assert!(app.popup.is_none());
    assert_eq!(app.closing_popup, Some(first));

    dispatch(&mut app, Message::TogglePopup);
    assert!(
        app.popup.is_none(),
        "no second popup while the first is dying"
    );
    assert_eq!(app.pending_open, Some(PendingOpen::IconClick));

    dispatch(
        &mut app,
        Message::PopupDestroyed(cosmic::iced::window::Id::unique()),
    );
    assert!(
        app.popup.is_none(),
        "an unrelated window closing changes nothing"
    );
    assert_eq!(app.closing_popup, Some(first));

    dispatch(&mut app, Message::PopupDestroyed(first));
    let second = app
        .popup
        .expect("the pending toggle opens after the surface is gone");
    assert_ne!(second, first);
    assert_eq!(app.closing_popup, None);
    assert!(app.pending_open.is_none());
    assert_eq!(app.popup_surface, Some(PopupSurface::AnchoredPopup));
}

#[test]
fn pending_toggle_opens_after_the_timeout_when_the_backend_never_confirms() {
    let mut app = AppModel::default();
    dispatch(&mut app, Message::ToggleViaIpc);
    let first = app.popup.expect("popup should open");
    dispatch(&mut app, Message::ToggleViaIpc);
    dispatch(&mut app, Message::ToggleViaIpc);
    assert!(app.popup.is_none());

    dispatch(&mut app, Message::PendingOpenTimeout);

    assert!(app.popup.is_some());
    assert_eq!(app.closing_popup, None);
    assert!(app.pending_open.is_none());
    assert_eq!(app.popup_surface, Some(PopupSurface::LayerSurface));
    let _ = first;
}

#[test]
fn pending_open_timeout_without_a_waiting_toggle_is_ignored() {
    let mut app = AppModel::default();
    dispatch(&mut app, Message::ToggleViaIpc);
    let popup = app.popup.unwrap();

    dispatch(&mut app, Message::PendingOpenTimeout);

    assert_eq!(app.popup, Some(popup));
    assert!(app.closing_popup.is_none());
}

#[test]
fn closing_a_popup_clears_keyboard_focus_for_the_next_one() {
    let mut app = AppModel::default();
    dispatch(&mut app, Message::ToggleViaIpc);
    app.keyboard_focus = Some((0, crate::app::model::FocusPart::Entry));
    app.hovered_focus = Some((0, crate::app::model::FocusPart::Pin));

    dispatch(&mut app, Message::ToggleViaIpc);

    assert!(app.keyboard_focus.is_none());
    assert!(app.hovered_focus.is_none());
}

#[test]
fn popup_open_trace_starts_on_open_and_clears_after_first_view() {
    let mut app = AppModel::default();
    app.history.push_back(text_item("row", false));
    app.recompute_filtered_indices();
    let popup_id = cosmic::iced::window::Id::unique();
    app.popup = Some(popup_id);

    app.begin_popup_open_trace("test");
    assert!(app.popup_open_trace_pending_for_test());

    let _ = view::view_window(&app, popup_id);
    assert!(app.popup_open_trace_pending_for_test());

    dispatch(&mut app, Message::PopupRedraw(popup_id));
    assert!(!app.popup_open_trace_pending_for_test());
}

#[test]
fn popup_controls_are_deferred_until_popup_opened() {
    let mut app = AppModel::default();

    dispatch(&mut app, Message::ToggleViaIpc);

    let popup_id = app.popup.expect("popup should be opened by toggle");
    assert!(!app.popup_controls_ready);

    dispatch(&mut app, Message::PopupOpened(popup_id));

    assert!(app.popup_controls_ready);
}

#[test]
fn popup_controls_ignore_open_for_other_window() {
    let mut app = AppModel::default();

    dispatch(&mut app, Message::ToggleViaIpc);

    let popup_id = app.popup.expect("popup should be opened by toggle");
    let other_id = cosmic::iced::window::Id::unique();
    assert_ne!(popup_id, other_id);

    dispatch(&mut app, Message::PopupOpened(other_id));

    assert!(!app.popup_controls_ready);
}

#[test]
fn popup_closed_cancels_pending_popup_open_trace() {
    let mut app = AppModel::default();
    app.history.push_back(text_item("row", false));
    app.recompute_filtered_indices();
    let popup_id = cosmic::iced::window::Id::unique();
    app.popup = Some(popup_id);
    app.popup_surface = Some(PopupSurface::AnchoredPopup);

    app.begin_popup_open_trace("test");
    assert!(app.popup_open_trace_pending_for_test());

    dispatch(&mut app, Message::PopupClosed(popup_id));
    assert!(!app.popup_open_trace_pending_for_test());
}

#[test]
fn toggle_popup_opens_anchored_popup_and_starts_trace() {
    let mut app = AppModel::default();

    dispatch(&mut app, Message::TogglePopup);

    assert!(app.popup.is_some());
    assert_eq!(app.popup_surface, Some(PopupSurface::AnchoredPopup));
    assert!(!app.popup_controls_ready);
    assert!(app.popup_open_trace_pending_for_test());
}

#[test]
fn toggle_via_ipc_opens_layer_surface_popup_and_starts_trace() {
    let mut app = AppModel::default();

    dispatch(&mut app, Message::ToggleViaIpc);

    assert!(app.popup.is_some());
    assert_eq!(app.popup_surface, Some(PopupSurface::LayerSurface));
    assert_eq!(
        app.toggle_popup_placement,
        Some(crate::app::surfaces::TogglePopupPlacement::ActiveMonitorStrip)
    );
    assert!(!app.popup_controls_ready);
    assert!(app.popup_open_trace_pending_for_test());
}

#[test]
fn layer_popup_view_fills_its_configured_surface_without_autosizing() {
    let mut app = AppModel::default();
    let popup_id = cosmic::iced::window::Id::unique();
    app.popup = Some(popup_id);
    app.popup_surface = Some(PopupSurface::LayerSurface);
    app.toggle_popup_placement = Some(
        crate::app::surfaces::TogglePopupPlacement::NearFocusedWindow {
            rect: crate::services::toplevel::WindowRect {
                x: 1923,
                y: 613,
                width: 560,
                height: 400,
            },
            right_margin: 269,
        },
    );

    let popup = view::view_window(&app, popup_id);
    assert_eq!(
        popup.as_widget().size(),
        cosmic::iced::Size::new(cosmic::iced::Length::Fill, cosmic::iced::Length::Fill)
    );
}

#[test]
fn anchored_popup_does_not_reuse_toggle_placement() {
    let mut app = AppModel::default();
    app.toggle_popup_placement =
        Some(crate::app::surfaces::TogglePopupPlacement::ActiveMonitorStrip);
    dispatch(&mut app, Message::TogglePopup);
    assert_eq!(app.popup_surface, Some(PopupSurface::AnchoredPopup));
    assert!(app.toggle_popup_placement.is_none());
}

#[test]
fn prewarm_for_first_popup_caches_existing_image_thumbnails() {
    let mut app = AppModel::default();
    app.history.push_back(HistoryItem {
        entry: image_entry(17),
        pinned: false,
    });

    prewarm_for_first_popup(&mut app);

    assert_eq!(app.thumbnail_handles.len(), 1);
}

#[test]
fn window_unfocused_closes_matching_layer_surface_popup() {
    let mut app = AppModel::default();
    let id = cosmic::iced::window::Id::unique();
    app.popup = Some(id);
    app.popup_surface = Some(PopupSurface::LayerSurface);
    app.search_query = "query".into();

    dispatch(&mut app, Message::WindowUnfocused(id));

    assert!(app.popup.is_none());
    assert!(app.search_query.is_empty());
}

#[test]
fn window_unfocused_ignores_anchored_popup() {
    let mut app = AppModel::default();
    let id = cosmic::iced::window::Id::unique();
    app.popup = Some(id);
    app.popup_surface = Some(PopupSurface::AnchoredPopup);
    app.search_query = "query".into();

    dispatch(&mut app, Message::WindowUnfocused(id));

    assert_eq!(app.popup, Some(id));
    assert_eq!(app.popup_surface, Some(PopupSurface::AnchoredPopup));
    assert_eq!(app.search_query, "query");
}

#[test]
fn window_unfocused_ignores_other_window_ids() {
    let mut app = AppModel::default();
    let id = cosmic::iced::window::Id::unique();
    let other_id = cosmic::iced::window::Id::unique();
    app.popup = Some(id);
    app.popup_surface = Some(PopupSurface::LayerSurface);
    app.search_query = "query".into();

    dispatch(&mut app, Message::WindowUnfocused(other_id));

    assert_eq!(app.popup, Some(id));
    assert_eq!(app.popup_surface, Some(PopupSurface::LayerSurface));
    assert_eq!(app.search_query, "query");
}

//! Row action buttons: pin, preview, and delete.

use super::super::super::style::{
    ControlTone, control_button_class, control_svg_style, dimmed_svg_style,
    highlight_history_target,
};
use super::super::{RowContent, RowRenderState};
use crate::app::model::FocusPart;
use crate::app::{Message, icons};
use crate::fl;
use cosmic::iced::{Alignment, Length};
use cosmic::prelude::*;
use cosmic::widget;

/// Space between two row action buttons.
const ACTION_GAP: f32 = 2.0;
/// Edge of a row action button: a 14 px glyph in a 22 px target.
const ACTION_SIZE: f32 = 22.0;
/// Padding around a row action glyph.
const ACTION_PADDING: f32 = 4.0;
/// Size of a row action glyph.
const ACTION_ICON_SIZE: u16 = 14;
/// Width of the rail: a button plus the gap that keeps it off the card's edge.
const ACTION_RAIL_WIDTH: f32 = 36.0;

/// Row actions in a rail beside the entry. With a preview they read pin,
/// preview, delete from top to bottom, so delete is never next to pin.
/// Without one, delete moves up and a slashed eye that cannot be activated
/// takes the last place.
pub(super) fn row_actions(state: &RowRenderState) -> Element<'static, Message> {
    let pin_active = state.row_keyboard_focus == Some(FocusPart::Pin)
        || state.hovered_focus == Some(FocusPart::Pin);
    let preview_active = state.row_keyboard_focus == Some(FocusPart::Preview)
        || state.hovered_focus == Some(FocusPart::Preview)
        || state.preview_open;
    let remove_active = state.row_keyboard_focus == Some(FocusPart::Remove)
        || state.hovered_focus == Some(FocusPart::Remove);
    let has_preview = matches!(
        &state.content,
        RowContent::Text {
            overlay_available: true,
            ..
        } | RowContent::Image { .. }
    );

    let mut actions = widget::column::Column::new()
        .spacing(ACTION_GAP)
        .align_x(Alignment::Center)
        .push(pin_button(state, pin_active));
    if has_preview {
        actions = actions.push(preview_button(state, preview_active));
    }
    actions = actions.push(remove_button(state, remove_active));
    if !has_preview {
        actions = actions.push(unavailable_preview());
    }

    widget::container(actions)
        .width(ACTION_RAIL_WIDTH)
        .height(Length::Fill)
        .align_y(Alignment::Center)
        .into()
}

/// The preview slot of a row that has nothing to preview: an eye with a
/// slash, dimmed, with no action.
fn unavailable_preview() -> Element<'static, Message> {
    widget::tooltip(
        widget::container(
            widget::icon(icons::preview_unavailable_icon())
                .class(dimmed_svg_style())
                .size(ACTION_ICON_SIZE),
        )
        .width(ACTION_SIZE)
        .height(ACTION_SIZE)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center),
        widget::text(fl!("preview-unavailable")),
        widget::tooltip::Position::Top,
    )
    .into()
}

/// Pin toggle; `active` marks the button as hovered or keyboard-focused.
fn pin_button(state: &RowRenderState, active: bool) -> Element<'static, Message> {
    let tone = if state.pinned || active {
        ControlTone::Accent
    } else {
        ControlTone::Neutral
    };

    let pin_icon = widget::icon(if state.pinned {
        icons::pin_icon_pinned()
    } else {
        icons::pin_icon()
    })
    .class(control_svg_style(tone))
    .size(ACTION_ICON_SIZE);

    let pin_button = widget::button::custom(pin_icon)
        .class(control_button_class(tone))
        .padding(ACTION_PADDING)
        .on_press(Message::TogglePin(state.idx))
        .width(Length::Shrink);

    widget::mouse_area(highlight_history_target(
        widget::tooltip(
            pin_button,
            widget::text(if state.pinned {
                fl!("unpin")
            } else {
                fl!("pin")
            }),
            widget::tooltip::Position::Top,
        )
        .into(),
        active,
    ))
    .on_enter(Message::HoverEntry(Some((state.idx, FocusPart::Pin))))
    .on_exit(Message::HoverEntry(Some((state.idx, FocusPart::Entry))))
    .into()
}

/// Delete button; `active` marks the button as hovered or keyboard-focused.
fn remove_button(state: &RowRenderState, active: bool) -> Element<'static, Message> {
    let tone = if active {
        ControlTone::Destructive
    } else {
        ControlTone::Neutral
    };
    let remove_button = widget::button::custom(
        widget::icon(icons::remove_icon())
            .class(control_svg_style(tone))
            .size(ACTION_ICON_SIZE),
    )
    .class(control_button_class(tone))
    .padding(ACTION_PADDING)
    .on_press(Message::RemoveHistory(state.idx))
    .width(Length::Shrink);

    widget::mouse_area(highlight_history_target(
        widget::tooltip(
            remove_button,
            widget::text(fl!("remove")),
            widget::tooltip::Position::Top,
        )
        .into(),
        active,
    ))
    .on_enter(Message::HoverEntry(Some((state.idx, FocusPart::Remove))))
    .on_exit(Message::HoverEntry(Some((state.idx, FocusPart::Entry))))
    .into()
}

/// Preview button; `active` marks the button as hovered or keyboard-focused.
fn preview_button(state: &RowRenderState, active: bool) -> Element<'static, Message> {
    let tone = if active {
        ControlTone::Accent
    } else {
        ControlTone::Neutral
    };
    let preview_button = widget::button::custom(
        widget::icon(icons::preview_icon())
            .class(control_svg_style(tone))
            .size(ACTION_ICON_SIZE),
    )
    .class(control_button_class(tone))
    .padding(ACTION_PADDING)
    .on_press(Message::OpenPreview(state.idx))
    .width(Length::Shrink);

    widget::mouse_area(highlight_history_target(
        widget::tooltip(
            preview_button,
            widget::text(fl!("preview")),
            widget::tooltip::Position::Top,
        )
        .into(),
        active,
    ))
    .on_enter(Message::HoverEntry(Some((state.idx, FocusPart::Preview))))
    .on_exit(Message::HoverEntry(Some((state.idx, FocusPart::Entry))))
    .into()
}

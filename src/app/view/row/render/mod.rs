mod actions;
mod content;

use super::super::style::{
    highlight_history_target, pressed_entry_button_style, transparent_entry_button_style,
};
use super::state::RowRenderState;
use super::{IMAGE_ROW_HEIGHT, TEXT_ROW_HEIGHT};
use crate::app::Message;
use crate::app::model::FocusPart;
use cosmic::iced::core::widget::Id;
use cosmic::iced::{Alignment, Length};
use cosmic::prelude::*;
use cosmic::widget;

/// Layout id of the card of the history entry at `idx`.
pub(in crate::app) fn row_id(idx: usize) -> Id {
    Id::from(format!("history-row-{idx}"))
}

pub(in crate::app) fn history_row(state: RowRenderState) -> Element<'static, Message> {
    let is_image = matches!(state.content, super::RowContent::Image { .. });
    // Both kinds of row are tall enough for the three-button rail; text rows
    // show up to three lines, image rows keep the reference height.
    let height = Length::Fixed(if is_image {
        IMAGE_ROW_HEIGHT
    } else {
        TEXT_ROW_HEIGHT
    });

    let label = content::row_label(
        &state,
        state.row_is_hovered || state.row_keyboard_focus.is_some(),
    );

    let copy_button = widget::button::custom(label)
        .class(cosmic::theme::Button::Custom {
            active: Box::new(|_, theme| transparent_entry_button_style(theme)),
            disabled: Box::new(transparent_entry_button_style),
            hovered: Box::new(|_, theme| transparent_entry_button_style(theme)),
            pressed: Box::new(|_, theme| pressed_entry_button_style(theme)),
        })
        .on_press(Message::CopyFromHistory(state.idx))
        .width(Length::Fill)
        .height(height)
        .padding([8, 12]);

    let entry_active = state.row_keyboard_focus == Some(FocusPart::Entry)
        || state.hovered_focus == Some(FocusPart::Entry);

    let copy_button_elem = widget::mouse_area(highlight_history_target(
        widget::container(copy_button).width(Length::Fill).into(),
        entry_active,
    ));

    let entry = widget::row::Row::new()
        .push(copy_button_elem)
        .push(actions::row_actions(&state))
        .align_y(Alignment::Center)
        .width(Length::Fill);

    // One card per entry, as in the earlier lists; nothing in it depends on
    // hover or focus, so its height never changes under the pointer.
    let row_card = widget::container(entry)
        .class(cosmic::theme::Container::Card)
        .width(Length::Fill)
        .height(height)
        .clip(true)
        .id(row_id(state.idx));

    widget::mouse_area(row_card)
        .on_enter(Message::HoverEntry(Some((state.idx, FocusPart::Entry))))
        .on_exit(Message::HoverEntry(None))
        .into()
}

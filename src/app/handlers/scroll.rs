use crate::app::{AppModel, Message};
use cosmic::iced::Rectangle;
use cosmic::iced::Vector;
use cosmic::iced::core::widget::Id;
use cosmic::iced::core::widget::operation::{Operation, Scrollable};
use cosmic::iced::widget::scrollable::{self, AbsoluteOffset};
use cosmic::prelude::*;

const TEXT_OVERLAY_KEYBOARD_SCROLL_DELTA: f32 = 48.0;

/// Scrolls the text preview overlay up by one keyboard step.
pub(super) fn scroll_text_overlay_up() -> Task<cosmic::Action<Message>> {
    scroll_text_overlay_by(-TEXT_OVERLAY_KEYBOARD_SCROLL_DELTA)
}

/// Scrolls the text preview overlay down by one keyboard step.
pub(super) fn scroll_text_overlay_down() -> Task<cosmic::Action<Message>> {
    scroll_text_overlay_by(TEXT_OVERLAY_KEYBOARD_SCROLL_DELTA)
}

fn scroll_text_overlay_by(delta_y: f32) -> Task<cosmic::Action<Message>> {
    scrollable::scroll_by(
        crate::app::text_overlay_scroll_id(),
        AbsoluteOffset { x: 0.0, y: delta_y },
    )
}

/// Scrolls the history so the keyboard-selected row is visible.
///
/// Rows are as tall as their text makes them, so instead of estimating where
/// a row lies, [`EnsureRowVisible`] reads the bounds the row was laid out
/// with and scrolls by exactly the amount that is missing.
pub(super) fn scroll_selection_into_view(
    _app: &AppModel,
    selected_index: usize,
) -> Task<cosmic::Action<Message>> {
    cosmic::iced::runtime::task::widget(EnsureRowVisible {
        row: crate::app::view::row_id(selected_index),
        bounds: None,
    })
    .map(|_| cosmic::Action::None)
}

/// How far the row at `row` has to move to lie inside `viewport`; `0.0` when
/// it already does. Positive values scroll down.
#[must_use]
pub(super) fn scroll_shortfall(row: Rectangle, viewport: Rectangle) -> f32 {
    if row.y < viewport.y {
        row.y - viewport.y
    } else if row.y + row.height > viewport.y + viewport.height {
        row.y + row.height - (viewport.y + viewport.height)
    } else {
        0.0
    }
}

/// Widget operation that brings one history row into view. Rows are visited
/// before the scrollable that contains them, so the row's bounds are known
/// by the time the history scrollable reports itself, together with how far
/// the list is scrolled.
struct EnsureRowVisible {
    row: Id,
    bounds: Option<Rectangle>,
}

impl Operation<()> for EnsureRowVisible {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<()>)) {
        operate(self);
    }

    fn container(&mut self, id: Option<&Id>, bounds: Rectangle) {
        if id == Some(&self.row) {
            self.bounds = Some(bounds);
        }
    }

    fn scrollable(
        &mut self,
        id: Option<&Id>,
        bounds: Rectangle,
        content_bounds: Rectangle,
        translation: Vector,
        state: &mut dyn Scrollable,
    ) {
        if id != Some(&crate::app::history_scroll_id()) {
            return;
        }
        let Some(row) = self.bounds.take() else {
            return;
        };
        // Rows report where they sit in the content; the scrollable's
        // translation is how far the list is scrolled down, moving them up.
        let row = row - translation;
        let shortfall = scroll_shortfall(row, bounds);
        if shortfall != 0.0 {
            state.scroll_by(
                AbsoluteOffset {
                    x: 0.0,
                    y: shortfall,
                },
                bounds,
                content_bounds,
            );
        }
    }
}

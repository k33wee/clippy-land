mod render;
mod state;

/// Height of every row, text or image: the three-button rail plus padding.
pub(in crate::app) const ROW_HEIGHT: f32 = 76.0;

/// Space between two history cards.
pub(in crate::app) const ROW_GAP: f32 = 4.0;
/// Extra space between the pinned entries and the rest of the history.
pub(in crate::app) const PINNED_GAP: f32 = 4.0;

pub(in crate::app) use render::{history_row, row_id};
pub(in crate::app) use state::{RowContent, RowRenderState};

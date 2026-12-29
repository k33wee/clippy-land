mod render;
mod state;

/// Height of a text row: three lines of excerpt, or the three-button rail
/// beside them, whichever is taller.
pub(in crate::app) const TEXT_ROW_HEIGHT: f32 = 98.0;
/// Height of an image row: the fixed thumbnail height plus its padding.
pub(in crate::app) const IMAGE_ROW_HEIGHT: f32 = 112.0;
/// Space between two history cards.
pub(in crate::app) const ROW_GAP: f32 = 4.0;
/// Extra space between the pinned entries and the rest of the history.
pub(in crate::app) const PINNED_GAP: f32 = 4.0;

pub(in crate::app) use render::{history_row, row_id};
pub(in crate::app) use state::{RowContent, RowRenderState};

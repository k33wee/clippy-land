//! Popup rendering: history list, previews, settings, and about pages.

mod popup;
mod row;
mod style;
pub(crate) mod summary;

#[cfg(test)]
mod tests;

pub(super) use popup::filtered_indices;
pub(in crate::app) use row::row_id;

use super::{AppModel, Message};
use cosmic::iced::window::Id;
use cosmic::prelude::*;

pub(super) fn view(app: &AppModel) -> Element<'_, Message> {
    if std::env::var_os("CLIPPY_LAND_DEBUG_VIEW").is_some() {
        crate::log_line!("[clippy-land view] main window popup={:?}", app.popup);
    }
    popup::view(app)
}

pub(super) fn view_window(app: &AppModel, id: Id) -> Element<'_, Message> {
    popup::view_window(app, id)
}

//! Application state: the model, its persisted history, and popup diagnostics.

mod state;
mod timing;

pub use state::{AppModel, FocusPart, SettingsDraft};
pub(in crate::app) use state::{
    HistoryItem, ImageMiBError, ImagePreview, PendingOpen, PopupSurface, parse_image_mib,
};

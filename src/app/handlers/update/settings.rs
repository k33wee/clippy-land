//! The settings form: drafts, instant toggles, and validated apply.

use super::shared::{parse_u32_field, parse_usize_field, prune_thumbnail_handles};
use crate::app::model::ImageMiBError;
use crate::app::model::SettingsDraft;
use crate::app::model::parse_image_mib;
use crate::app::{AppModel, Message};
use crate::fl;
use crate::services::clipboard;
use crate::settings::AppSettings;
use cosmic::prelude::*;

use super::super::{history, persistence};

fn image_mib_error_message(error: ImageMiBError) -> String {
    match error {
        ImageMiBError::NotANumber => fl!("error-mib-number"),
        ImageMiBError::OutOfRange => fl!("error-mib-range"),
    }
}

/// Applies `change` to the settings and saves them at once. Returns whether
/// the saved copy replaced `app.settings`; otherwise the previous settings stay
/// in effect and the form shows the save error.
fn persist_setting(app: &mut AppModel, change: impl FnOnce(&mut AppSettings)) -> bool {
    let mut updated = app.settings.clone();
    change(&mut updated);
    match updated.save() {
        Ok(()) => {
            app.settings = updated;
            app.settings_error = None;
            true
        }
        Err(err) => {
            app.settings_error = Some(fl!("settings-error-save", error = err.to_string()));
            false
        }
    }
}

/// Switches private mode and saves it: a restart must not resume recording
/// on its own, so the state is remembered rather than kept for the session.
fn set_private_mode(app: &mut AppModel, enabled: bool) {
    // Switched from the header, outside the form that would show a save error.
    if !persist_setting(app, |settings| settings.private_mode = enabled) {
        crate::log_line!(
            "private mode could not be saved; the previous setting stays in effect: {}",
            app.settings_error.as_deref().unwrap_or("")
        );
    }
}

/// Handles settings form messages; returns `None` when `message` belongs to
/// another handler, otherwise the work to run.
pub(super) fn handle(
    app: &mut AppModel,
    message: Message,
) -> Option<Task<cosmic::Action<Message>>> {
    match message {
        Message::ToggleSettingsPanel => {
            app.settings_open = !app.settings_open;
            app.about_open = false;
            app.settings_error = None;
            app.close_preview();
            app.hovered_index = None;
            app.keyboard_focus = None;
            app.hovered_focus = None;
            if app.settings_open {
                app.settings_draft = SettingsDraft::from_settings(&app.settings);
            }
            Some(Task::none())
        }
        Message::ToggleAbout => {
            app.about_open = !app.about_open;
            app.settings_open = false;
            app.settings_error = None;
            app.close_preview();
            app.hovered_index = None;
            app.keyboard_focus = None;
            app.hovered_focus = None;
            Some(Task::none())
        }
        Message::BackToHistory => {
            app.settings_open = false;
            app.about_open = false;
            app.settings_error = None;
            app.hovered_index = None;
            app.keyboard_focus = None;
            app.hovered_focus = None;
            Some(Task::none())
        }
        Message::SettingsMaxHistoryChanged(value) => {
            app.settings_draft.max_history = value;
            Some(Task::none())
        }
        Message::SettingsMaxPinnedChanged(value) => {
            app.settings_draft.max_pinned = value;
            Some(Task::none())
        }
        Message::SettingsMaxImageMibChanged(value) => {
            app.settings_draft.max_image_mib = value;
            Some(Task::none())
        }
        Message::SettingsMaxImageDimensionChanged(value) => {
            app.settings_draft.max_image_dimension_px = value;
            Some(Task::none())
        }
        Message::SettingsCaptureImagesToggled(enabled) => {
            if persist_setting(app, |settings| settings.capture_images = enabled) {
                clipboard::configure_image_capture(enabled);
            }
            Some(Task::none())
        }
        Message::SettingsPrivateModeToggled(enabled) => {
            set_private_mode(app, enabled);
            Some(Task::none())
        }
        Message::TogglePrivateMode => {
            set_private_mode(app, !app.settings.private_mode);
            Some(Task::none())
        }
        Message::SettingsPersistHistoryToggled(enabled) => {
            persist_setting(app, |settings| settings.persist_history = enabled);
            // What is saved of the unpinned entries changes at once.
            Some(persistence::history_changed(app))
        }
        Message::SettingsPasteOnActionToggled(enabled) => {
            persist_setting(app, |settings| {
                settings.paste_on_action = enabled;
                if enabled {
                    settings.close_popup_on_action = true;
                }
            });
            Some(Task::none())
        }
        Message::SettingsClosePopupOnActionToggled(enabled) => {
            persist_setting(app, |settings| {
                settings.close_popup_on_action = enabled;
                if !enabled {
                    settings.paste_on_action = false;
                }
            });
            Some(Task::none())
        }
        Message::ApplySettings => {
            let max_history = match parse_usize_field(&app.settings_draft.max_history) {
                Ok(v) => v,
                Err(err) => {
                    app.settings_error = Some(fl!("settings-error-history", error = err.message()));
                    return Some(Task::none());
                }
            };
            let max_pinned = match parse_usize_field(&app.settings_draft.max_pinned) {
                Ok(v) => v,
                Err(err) => {
                    app.settings_error = Some(fl!("settings-error-pinned", error = err.message()));
                    return Some(Task::none());
                }
            };
            let max_image_bytes = match parse_image_mib(&app.settings_draft.max_image_mib) {
                Ok(v) => v,
                Err(err) => {
                    app.settings_error = Some(fl!(
                        "settings-error-image-size",
                        error = image_mib_error_message(err)
                    ));
                    return Some(Task::none());
                }
            };
            let max_image_dimension_px =
                match parse_u32_field(&app.settings_draft.max_image_dimension_px) {
                    Ok(v) => v,
                    Err(err) => {
                        app.settings_error =
                            Some(fl!("settings-error-image-dimension", error = err.message()));
                        return Some(Task::none());
                    }
                };

            if !(AppSettings::MIN_HISTORY..=AppSettings::MAX_HISTORY).contains(&max_history) {
                app.settings_error = Some(fl!(
                    "settings-error-history-range",
                    min = (AppSettings::MIN_HISTORY as u32),
                    max = (AppSettings::MAX_HISTORY as u32)
                ));
                return Some(Task::none());
            }

            if !(AppSettings::MIN_PINNED..=AppSettings::MAX_PINNED).contains(&max_pinned) {
                app.settings_error = Some(fl!(
                    "settings-error-pinned-range",
                    min = (AppSettings::MIN_PINNED as u32),
                    max = (AppSettings::MAX_PINNED as u32)
                ));
                return Some(Task::none());
            }

            if max_pinned > max_history {
                app.settings_error = Some(fl!("settings-error-pinned-le-history"));
                return Some(Task::none());
            }

            if !(AppSettings::MIN_IMAGE_BYTES..=AppSettings::MAX_IMAGE_BYTES)
                .contains(&max_image_bytes)
            {
                app.settings_error = Some(fl!(
                    "settings-error-image-bytes-range",
                    min = (AppSettings::MIN_IMAGE_BYTES as u32),
                    max = (AppSettings::MAX_IMAGE_BYTES as u32)
                ));
                return Some(Task::none());
            }

            if !(AppSettings::MIN_IMAGE_DIMENSION_PX..=AppSettings::MAX_IMAGE_DIMENSION_PX)
                .contains(&max_image_dimension_px)
            {
                app.settings_error = Some(fl!(
                    "settings-error-image-dimension-range",
                    min = AppSettings::MIN_IMAGE_DIMENSION_PX,
                    max = AppSettings::MAX_IMAGE_DIMENSION_PX
                ));
                return Some(Task::none());
            }

            let updated = AppSettings {
                schema_version: 1,
                capture_images: app.settings.capture_images,
                private_mode: app.settings.private_mode,
                persist_history: app.settings.persist_history,
                paste_on_action: app.settings.paste_on_action,
                close_popup_on_action: app.settings.close_popup_on_action,
                max_history,
                max_pinned,
                max_image_bytes,
                max_image_dimension_px,
            }
            .normalized();

            if let Err(err) = updated.save() {
                app.settings_error = Some(fl!("settings-error-save", error = err.to_string()));
                return Some(Task::none());
            }

            app.settings = updated;
            app.settings_draft = SettingsDraft::from_settings(&app.settings);
            app.settings_error = None;
            app.settings_open = false;

            clipboard::configure_limits(
                app.settings.max_image_bytes,
                app.settings.max_image_dimension_px,
            );
            app.failed_thumbnails.clear();
            history::reconcile_limits(&mut app.history, &app.settings);
            prune_thumbnail_handles(app);
            app.close_preview();
            app.recompute_filtered_indices();
            // New limits may have trimmed the history.
            Some(persistence::history_changed(app))
        }
        _ => None,
    }
}

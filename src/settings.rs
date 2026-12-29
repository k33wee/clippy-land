//! Persistent user preferences, stored as TOML under the COSMIC config root.
//!
//! Values loaded from disk are clamped to the supported ranges by
//! [`AppSettings::normalized`], so an edited or outdated config file can never
//! produce an unusable applet.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// User preferences; every field falls back to [`AppSettings::default`] when
/// missing from the config file.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default)]
pub struct AppSettings {
    /// Config format version; always rewritten to 1 when saving.
    pub schema_version: u8,
    /// Record newly copied images, including images copied as local files.
    pub capture_images: bool,
    /// Private mode: record nothing until it is switched off again. Persisted
    /// so that a restart cannot silently resume recording.
    pub private_mode: bool,
    /// Save the whole history between sessions; off, only pinned entries are.
    pub persist_history: bool,
    /// Paste the selected clipboard entry into the previously focused app.
    /// Paste the selected clipboard entry into the previously focused app.
    pub paste_on_action: bool,
    /// Close the popup after copying or pasting an entry.
    pub close_popup_on_action: bool,
    /// Newest-first entries kept in memory, pinned ones included.
    pub max_history: usize,
    /// Pinned entries kept when the history is trimmed.
    pub max_pinned: usize,
    /// Largest image transfer recorded from the clipboard, in bytes.
    pub max_image_bytes: usize,
    /// Largest image width or height recorded from the clipboard, in pixels.
    pub max_image_dimension_px: u32,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            schema_version: 1,
            capture_images: true,
            private_mode: false,
            persist_history: true,
            paste_on_action: true,
            close_popup_on_action: true,
            max_history: 200,
            max_pinned: 20,
            max_image_bytes: 8 * 1024 * 1024,
            max_image_dimension_px: 8192,
        }
    }
}

// The numeric bounds below are inclusive on both ends.
impl AppSettings {
    /// Smallest supported history length.
    pub const MIN_HISTORY: usize = 30;
    /// Largest supported history length.
    pub const MAX_HISTORY: usize = 5000;
    /// Pinned history may be disabled entirely.
    pub const MIN_PINNED: usize = 0;
    /// Largest supported number of pinned entries.
    pub const MAX_PINNED: usize = 500;
    /// Smallest supported image size limit (256 KiB).
    pub const MIN_IMAGE_BYTES: usize = 256 * 1024;
    /// Largest supported image size limit (64 MiB).
    pub const MAX_IMAGE_BYTES: usize = 64 * 1024 * 1024;
    /// Smallest supported image dimension limit, in pixels.
    pub const MIN_IMAGE_DIMENSION_PX: u32 = 512;
    /// Largest supported image dimension limit, in pixels.
    pub const MAX_IMAGE_DIMENSION_PX: u32 = 16384;

    /// Clamps every field into its supported range and applies the
    /// relationships between fields (auto-paste requires closing the popup,
    /// pins never exceed the history length).
    #[must_use]
    pub fn normalized(mut self) -> Self {
        self.schema_version = 1;
        if self.paste_on_action {
            // Auto-paste relies on closing the popup first so focus can return
            // to the previously active application.
            self.close_popup_on_action = true;
        }
        self.max_history = self.max_history.clamp(Self::MIN_HISTORY, Self::MAX_HISTORY);
        self.max_pinned = self.max_pinned.clamp(Self::MIN_PINNED, Self::MAX_PINNED);
        self.max_pinned = self.max_pinned.min(self.max_history);
        self.max_image_bytes = self
            .max_image_bytes
            .clamp(Self::MIN_IMAGE_BYTES, Self::MAX_IMAGE_BYTES);
        self.max_image_dimension_px = self
            .max_image_dimension_px
            .clamp(Self::MIN_IMAGE_DIMENSION_PX, Self::MAX_IMAGE_DIMENSION_PX);
        self
    }

    /// Loads the settings from the configured path, or the defaults when the
    /// file is missing, unreadable, or fails to parse.
    pub fn load() -> Self {
        let Some(path) = config_path() else {
            return Self::default();
        };

        Self::load_from_path(&path)
    }

    /// Writes the normalized settings to the configured path, creating parent
    /// directories as needed.
    ///
    /// # Errors
    ///
    /// Returns an error when no config path can be determined, or when the
    /// file cannot be written.
    pub fn save(&self) -> io::Result<()> {
        let path = config_path().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                "Cannot determine config path (missing HOME/XDG_CONFIG_HOME)",
            )
        })?;

        self.save_to_path(&path)
    }

    /// Loads settings from `path`, falling back to the defaults like [`AppSettings::load`].
    pub(crate) fn load_from_path(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };

        toml::from_str::<AppSettings>(&raw)
            .map(Self::normalized)
            .unwrap_or_else(|_| Self::default())
    }

    /// Writes the normalized settings to `path`, like [`AppSettings::save`].
    ///
    /// # Errors
    ///
    /// Returns an error when serialization or writing fails.
    pub(crate) fn save_to_path(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let normalized = self.clone().normalized();
        let serialized = toml::to_string_pretty(&normalized).map_err(|err| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("failed to serialize settings: {err}"),
            )
        })?;

        fs::write(path, serialized)
    }
}

fn config_path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("CLIPPY_LAND_CONFIG") {
        let path = PathBuf::from(explicit);
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }

    let config_dir = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;

    Some(config_dir.join("clippy-land").join("config.toml"))
}

#[cfg(test)]
mod tests {
    use super::AppSettings;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn defaults_are_valid_and_normalized() {
        let settings = AppSettings::default().normalized();

        assert_eq!(settings.schema_version, 1);
        assert!(settings.capture_images);
        assert!(!settings.private_mode);
        assert!(settings.persist_history);
        assert!(settings.paste_on_action);
        assert!(settings.close_popup_on_action);
        assert!(settings.max_history >= AppSettings::MIN_HISTORY);
        assert!(settings.max_history <= AppSettings::MAX_HISTORY);
        assert!(settings.max_pinned <= settings.max_history);
        assert!(settings.max_image_bytes >= AppSettings::MIN_IMAGE_BYTES);
        assert!(settings.max_image_bytes <= AppSettings::MAX_IMAGE_BYTES);
        assert!(settings.max_image_dimension_px >= AppSettings::MIN_IMAGE_DIMENSION_PX);
        assert!(settings.max_image_dimension_px <= AppSettings::MAX_IMAGE_DIMENSION_PX);
    }

    #[test]
    fn normalization_clamps_and_relates_fields() {
        let raw = AppSettings {
            schema_version: 9,
            capture_images: false,
            private_mode: true,
            persist_history: false,
            paste_on_action: false,
            close_popup_on_action: false,
            max_history: 1,
            max_pinned: 9999,
            max_image_bytes: 1,
            max_image_dimension_px: 99_999,
        };

        let normalized = raw.normalized();

        assert_eq!(normalized.schema_version, 1);
        assert!(!normalized.capture_images);
        assert!(normalized.private_mode);
        assert!(!normalized.persist_history);
        assert!(!normalized.paste_on_action);
        assert!(!normalized.close_popup_on_action);
        assert_eq!(normalized.max_history, AppSettings::MIN_HISTORY);
        assert_eq!(normalized.max_pinned, AppSettings::MIN_HISTORY);
        assert_eq!(normalized.max_image_bytes, AppSettings::MIN_IMAGE_BYTES);
        assert_eq!(
            normalized.max_image_dimension_px,
            AppSettings::MAX_IMAGE_DIMENSION_PX
        );
    }

    #[test]
    fn paste_on_action_requires_popup_close() {
        let settings = AppSettings {
            paste_on_action: true,
            close_popup_on_action: false,
            ..AppSettings::default()
        }
        .normalized();

        assert!(settings.close_popup_on_action);
    }

    #[test]
    fn older_config_keeps_image_capture_enabled() {
        let settings: AppSettings = toml::from_str("max_history = 300").unwrap();
        assert!(settings.capture_images);
        assert_eq!(settings.max_history, 300);
    }

    #[test]
    fn older_config_without_private_mode_loads_as_off() {
        let settings: AppSettings = toml::from_str("max_history = 300").unwrap();
        assert!(!settings.private_mode);
    }

    #[test]
    fn private_mode_key_does_not_break_older_versions() {
        use serde::Deserialize;

        // What a release without private mode deserializes: it must be able to
        // read a config written by this version.
        #[derive(Deserialize)]
        #[serde(default)]
        struct OlderSettings {
            capture_images: bool,
            paste_on_action: bool,
            max_history: usize,
        }
        impl Default for OlderSettings {
            fn default() -> Self {
                Self {
                    capture_images: true,
                    paste_on_action: true,
                    max_history: 200,
                }
            }
        }

        let written = toml::to_string_pretty(&AppSettings {
            private_mode: true,
            ..AppSettings::default()
        })
        .unwrap();
        assert!(written.contains("private_mode = true"));

        let older: OlderSettings = toml::from_str(&written).unwrap();
        assert!(older.capture_images);
        assert_eq!(older.max_history, 200);
    }

    #[test]
    fn save_and_load_round_trip_path() {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after unix epoch")
            .as_nanos();
        let path = std::env::temp_dir().join(format!("clippy-land-settings-{unique}.toml"));

        let settings = AppSettings {
            schema_version: 1,
            capture_images: false,
            private_mode: true,
            persist_history: false,
            paste_on_action: false,
            close_popup_on_action: true,
            max_history: 333,
            max_pinned: 22,
            max_image_bytes: 2 * 1024 * 1024,
            max_image_dimension_px: 4096,
        }
        .normalized();

        settings
            .save_to_path(&path)
            .expect("settings should save to path");

        let loaded = AppSettings::load_from_path(&path);
        assert_eq!(loaded, settings);

        let _ = std::fs::remove_file(path);
    }
}

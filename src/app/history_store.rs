//! History saved between sessions: a TOML manifest plus a sibling directory
//! holding image blobs and thumbnails. Blobs are named by content, so each
//! one is written once however often the history changes.
//!
//! The manifest of versions that saved pinned entries only is read as it is;
//! its entries are written back in the current format by the first save.

use crate::app::model::HistoryItem;
use crate::services::clipboard::ClipboardEntry;
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u8 = 2;
/// Schema of the manifest that held pinned entries only.
const PINNED_ONLY_SCHEMA_VERSION: u8 = 1;
#[cfg(not(test))]
const STATE_DIR_NAME: &str = "clippy-land";
#[cfg(not(test))]
const MANIFEST_FILE_NAME: &str = "history.toml";
/// Manifest of the versions before the whole history was saved.
#[cfg(not(test))]
const PINNED_ONLY_MANIFEST_FILE_NAME: &str = "pinned-history.toml";

/// Only the owner should be able to read the clipboard history.
const PRIVATE_FILE_MODE: u32 = 0o600;

#[derive(Debug, Clone, Deserialize, Serialize)]
struct HistoryFile {
    schema_version: u8,
    #[serde(default)]
    entries: Vec<PersistedEntry>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct PersistedEntry {
    kind: PersistedEntryKind,
    /// Absent in the pinned-only manifest, whose entries are all pinned.
    #[serde(default)]
    pinned: bool,
    text: Option<String>,
    mime: Option<String>,
    hash: Option<u64>,
    bytes_len: Option<usize>,
    bytes_file: Option<String>,
    thumbnail_file: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
enum PersistedEntryKind {
    Text,
    Image,
}

/// Where the history is saved, if a location can be determined.
struct Locations {
    manifest: PathBuf,
    /// Manifest of an older version beside the current one, if there can be
    /// one.
    pinned_only_manifest: Option<PathBuf>,
}

/// The history as it was saved last time, before the settings are applied.
#[derive(Debug, Default)]
pub(in crate::app) struct Loaded {
    pub(in crate::app) history: VecDeque<HistoryItem>,
    /// True when the history on disk does not match what the settings call
    /// for: a manifest to migrate, or entries the settings leave out.
    pub(in crate::app) unsaved: bool,
    /// Pinned-only manifest of an older version, to be removed once its
    /// entries have been saved in the current format.
    pub(in crate::app) pinned_only_manifest: Option<PathBuf>,
}

/// Loads the saved history, newest entry first and capped to the settings,
/// keeping unpinned entries only while the settings ask for them.
pub(in crate::app) fn load(settings: &AppSettings) -> Loaded {
    let Some(locations) = locations() else {
        return Loaded::default();
    };

    // An existing manifest is the history, even when it cannot be read: an
    // older manifest beside it must never come back over a newer file.
    if locations.manifest.exists() {
        return load_manifest(&locations.manifest, settings).unwrap_or_default();
    }

    // Nothing saved yet in the current place: start from what an older
    // version left, which the first save then writes in the current format.
    locations
        .pinned_only_manifest
        .as_deref()
        .and_then(|legacy| load_manifest(legacy, settings))
        .map(|loaded| Loaded {
            unsaved: true,
            pinned_only_manifest: locations.pinned_only_manifest,
            ..loaded
        })
        .unwrap_or_default()
}

/// Saves `history`, replacing the previous manifest and removing blobs that
/// are no longer referenced; unpinned entries only while `keep_unpinned` is
/// set. Failures are returned to the caller, which logs them.
pub(in crate::app) fn save(history: &VecDeque<HistoryItem>, keep_unpinned: bool) -> io::Result<()> {
    let Some(locations) = locations() else {
        return Ok(());
    };

    save_to_path(history, keep_unpinned, &locations.manifest).inspect_err(|err| {
        crate::log_line!("failed to save clipboard history: {err}");
    })
}

/// Removes the manifest of an older version and its blobs. Called only after
/// the entries it held are saved in the current format.
pub(in crate::app) fn remove_pinned_only_manifest(path: &Path) {
    let blob_dir = blob_dir_for(path);
    if let Err(err) = remove_file_if_exists(path) {
        crate::log_line!("failed to remove {path:?}: {err}");
    }
    if let Err(err) = remove_dir_all_if_exists(&blob_dir) {
        crate::log_line!("failed to remove {blob_dir:?}: {err}");
    }
}

/// Reads `path`, keeping at most the configured history and applying the
/// settings to the saved entries. `None` when there is nothing readable.
fn load_manifest(path: &Path, settings: &AppSettings) -> Option<Loaded> {
    let raw = fs::read_to_string(path).ok()?;
    let schema_version = toml::from_str::<HistoryFile>(&raw).ok()?.schema_version;
    if schema_version != SCHEMA_VERSION && schema_version != PINNED_ONLY_SCHEMA_VERSION {
        return None;
    }
    let pinned_only = schema_version == PINNED_ONLY_SCHEMA_VERSION;

    let file = toml::from_str::<HistoryFile>(&raw).ok()?;
    let blob_dir = blob_dir_for(path);
    let max_pinned = settings.max_pinned.min(AppSettings::MAX_PINNED);
    let mut history = VecDeque::new();
    let mut pins_seen = 0;
    let mut left_out = 0;
    for mut entry in file.entries {
        entry.pinned |= pinned_only;
        if entry.pinned {
            pins_seen += 1;
            // Pins saved beyond the current pin limit come back unpinned.
            if pins_seen > max_pinned {
                entry.pinned = false;
                left_out += 1;
            }
        }
        if !entry.pinned && !settings.persist_history {
            left_out += 1;
            continue;
        }
        match entry.into_history_item(&blob_dir) {
            Some(item) => history.push_back(item),
            None => left_out += 1,
        }
    }
    // The saved order has the oldest unpinned entries last.
    while history.len() > settings.max_history {
        let removed = history.pop_back();
        debug_assert!(removed.is_some());
        left_out += 1;
    }

    Some(Loaded {
        history,
        unsaved: left_out > 0,
        pinned_only_manifest: None,
    })
}

/// Writes atomically through a temporary file, then prunes the blob directory.
///
/// # Errors
///
/// Returns an error when the manifest or any blob cannot be written.
fn save_to_path(
    history: &VecDeque<HistoryItem>,
    keep_unpinned: bool,
    path: &Path,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        create_private_dir(parent)?;
    }

    let blob_dir = blob_dir_for(path);
    let mut blob_files_to_keep = HashSet::new();
    let entries = history
        .iter()
        .filter(|item| item.pinned || keep_unpinned)
        .map(|item| entry_to_persisted(item, &blob_dir, &mut blob_files_to_keep))
        .collect::<io::Result<Vec<_>>>()?;

    let serialized = toml::to_string_pretty(&HistoryFile {
        schema_version: SCHEMA_VERSION,
        entries,
    })
    .map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("failed to serialize history: {err}"),
        )
    })?;

    let temporary = temp_path_for(path);
    write_private(&temporary, serialized.as_bytes())?;
    fs::rename(&temporary, path)?;
    cleanup_blob_dir(&blob_dir, &blob_files_to_keep)?;

    Ok(())
}

fn entry_to_persisted(
    item: &HistoryItem,
    blob_dir: &Path,
    blob_files_to_keep: &mut HashSet<String>,
) -> io::Result<PersistedEntry> {
    match &item.entry {
        ClipboardEntry::Text(text) => Ok(PersistedEntry {
            kind: PersistedEntryKind::Text,
            pinned: item.pinned,
            text: Some(text.clone()),
            mime: None,
            hash: None,
            bytes_len: None,
            bytes_file: None,
            thumbnail_file: None,
        }),
        ClipboardEntry::Image {
            mime,
            bytes,
            hash,
            thumbnail_png,
        } => {
            create_private_dir(blob_dir)?;

            let bytes_file = image_bytes_file_name(*hash, bytes.len());
            write_once(&blob_dir.join(&bytes_file), bytes)?;
            blob_files_to_keep.insert(bytes_file.clone());

            let thumbnail_file = if let Some(thumbnail_png) = thumbnail_png {
                let thumbnail_file = image_thumbnail_file_name(*hash);
                write_once(&blob_dir.join(&thumbnail_file), thumbnail_png)?;
                blob_files_to_keep.insert(thumbnail_file.clone());
                Some(thumbnail_file)
            } else {
                None
            };

            Ok(PersistedEntry {
                kind: PersistedEntryKind::Image,
                pinned: item.pinned,
                text: None,
                mime: Some(mime.clone()),
                hash: Some(*hash),
                bytes_len: Some(bytes.len()),
                bytes_file: Some(bytes_file),
                thumbnail_file,
            })
        }
    }
}

/// Writes `bytes` to `path` unless a file is already there: a blob keeps its
/// name as long as its content is in the history.
fn write_once(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if path.exists() {
        return Ok(());
    }

    let temporary = temp_path_for(path);
    write_private(&temporary, bytes)?;
    fs::rename(temporary, path)
}

/// Creates the directory and its parents, open to the owner only.
fn create_private_dir(path: &Path) -> io::Result<()> {
    fs::create_dir_all(path)?;
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_mode(0o700);
    fs::set_permissions(path, permissions)
}

/// Replaces the file with `bytes`, readable by the owner only.
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(PRIVATE_FILE_MODE)
        .open(path)?;
    file.write_all(bytes)?;
    // The rename that publishes the file must not reach the disk before the content.
    file.sync_all()
}

impl PersistedEntry {
    fn into_history_item(self, blob_dir: &Path) -> Option<HistoryItem> {
        match self.kind {
            PersistedEntryKind::Text => Some(HistoryItem {
                entry: ClipboardEntry::Text(self.text?),
                pinned: self.pinned,
            }),
            PersistedEntryKind::Image => {
                let mime = self.mime?;
                let hash = self.hash?;
                let bytes_len = self.bytes_len?;
                let bytes_file = self.bytes_file?;
                let bytes_path = safe_blob_path(blob_dir, &bytes_file)?;
                let bytes = fs::read(bytes_path).ok()?;
                if bytes.len() != bytes_len {
                    return None;
                }

                let thumbnail_png = self
                    .thumbnail_file
                    .and_then(|file_name| safe_blob_path(blob_dir, &file_name))
                    .and_then(|path| fs::read(path).ok())
                    .map(Into::into);

                Some(HistoryItem {
                    entry: ClipboardEntry::Image {
                        mime,
                        bytes: bytes.into(),
                        hash,
                        thumbnail_png,
                    },
                    pinned: self.pinned,
                })
            }
        }
    }
}

/// The manifest and, unless an explicit path is configured, the manifest an
/// older version may have left beside it.
#[cfg(not(test))]
fn locations() -> Option<Locations> {
    if let Some(explicit) = manifest_path_from_env() {
        return Some(Locations {
            manifest: explicit,
            pinned_only_manifest: None,
        });
    }

    let state_dir = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state"))
        })?;
    let app_dir = state_dir.join(STATE_DIR_NAME);

    Some(Locations {
        manifest: app_dir.join(MANIFEST_FILE_NAME),
        pinned_only_manifest: Some(app_dir.join(PINNED_ONLY_MANIFEST_FILE_NAME)),
    })
}

/// An explicit manifest path replaces every default location; the older
/// variable name still works, so existing setups and tests keep their file.
#[cfg(not(test))]
fn manifest_path_from_env() -> Option<PathBuf> {
    for name in ["CLIPPY_LAND_HISTORY", "CLIPPY_LAND_PINNED_HISTORY"] {
        if let Some(explicit) = std::env::var_os(name) {
            let path = PathBuf::from(explicit);
            if !path.as_os_str().is_empty() {
                return Some(path);
            }
        }
    }

    None
}

/// Tests always pass a path: nothing reads or writes the user's history.
#[cfg(test)]
fn locations() -> Option<Locations> {
    None
}

/// Directory holding the blobs of the manifest at `path`: same directory, same
/// stem, `.blobs` extension.
#[must_use]
fn blob_dir_for(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path
        .file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("history");

    parent.join(format!("{stem}.blobs"))
}

/// Joins `file_name` onto `blob_dir`, refusing anything that is not a plain
/// file name (no directories, no `..`), so a corrupted manifest cannot make
/// the applet read outside the blob directory.
#[must_use]
fn safe_blob_path(blob_dir: &Path, file_name: &str) -> Option<PathBuf> {
    let path = Path::new(file_name);
    if path.file_name()?.to_str()? != file_name {
        return None;
    }

    Some(blob_dir.join(path))
}

/// Staging file that is renamed over `path`.
#[must_use]
fn temp_path_for(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("history.toml");

    parent.join(format!(".{file_name}.tmp"))
}

/// Blob file name of an image: content hash and length. The hash covers the
/// MIME type as well, so the same pixels saved as another type get their own blob.
#[must_use]
fn image_bytes_file_name(hash: u64, bytes_len: usize) -> String {
    format!("{hash:016x}-{bytes_len}.bin")
}

/// Thumbnail file name of an image, keyed by the same hash as its blob.
#[must_use]
fn image_thumbnail_file_name(hash: u64) -> String {
    format!("{hash:016x}-thumbnail.png")
}

/// Deletes every file in `blob_dir` not listed in `blob_files_to_keep`, and
/// the whole directory when nothing is left to keep.
///
/// # Errors
///
/// Returns an error when a stale file cannot be removed.
fn cleanup_blob_dir(blob_dir: &Path, blob_files_to_keep: &HashSet<String>) -> io::Result<()> {
    if !blob_dir.exists() {
        return Ok(());
    }

    if blob_files_to_keep.is_empty() {
        return remove_dir_all_if_exists(blob_dir);
    }

    for entry in fs::read_dir(blob_dir)? {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(file_name) = file_name.to_str() else {
            continue;
        };

        if blob_files_to_keep.contains(file_name) {
            continue;
        }

        let path = entry.path();
        if path.is_dir() {
            remove_dir_all_if_exists(&path)?;
        } else {
            remove_file_if_exists(&path)?;
        }
    }

    Ok(())
}

fn remove_file_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

fn remove_dir_all_if_exists(path: &Path) -> io::Result<()> {
    match fs::remove_dir_all(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
#[path = "history_store/tests.rs"]
mod tests;

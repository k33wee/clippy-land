//! Pinned clipboard entries persisted across sessions: a TOML manifest plus a
//! sibling directory holding the image blobs and thumbnails.

use crate::app::model::HistoryItem;
use crate::services::clipboard::ClipboardEntry;
use crate::settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::collections::{HashSet, VecDeque};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const SCHEMA_VERSION: u8 = 1;
#[cfg(not(test))]
const STATE_DIR_NAME: &str = "clippy-land";
const MANIFEST_FILE_NAME: &str = "pinned-history.toml";

#[derive(Debug, Clone, Deserialize, Serialize)]
struct PinnedHistoryFile {
    schema_version: u8,
    entries: Vec<PersistedEntry>,
}

impl Default for PinnedHistoryFile {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            entries: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct PersistedEntry {
    kind: PersistedEntryKind,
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

/// Loads the pinned entries saved last time, newest-first, capped to the
/// configured pin limit; empty when nothing usable was saved.
pub(in crate::app) fn load(settings: &AppSettings) -> VecDeque<HistoryItem> {
    let Some(path) = pinned_history_path() else {
        return VecDeque::new();
    };

    load_from_path(&path, settings.max_pinned.min(AppSettings::MAX_PINNED))
}

/// Persists the pinned entries of `history`, replacing the previous manifest
/// and removing blobs that are no longer referenced. Failures are logged.
pub(in crate::app) fn save(history: &VecDeque<HistoryItem>) {
    let Some(path) = pinned_history_path() else {
        return;
    };

    if let Err(err) = save_to_path(history, &path) {
        crate::log_line!("failed to save pinned clipboard history: {err}");
    }
}

/// Loads from an explicit `path`, keeping at most `max_pinned` entries.
fn load_from_path(path: &Path, max_pinned: usize) -> VecDeque<HistoryItem> {
    let Ok(raw) = fs::read_to_string(path) else {
        return VecDeque::new();
    };

    let Ok(file) = toml::from_str::<PinnedHistoryFile>(&raw) else {
        return VecDeque::new();
    };

    if file.schema_version != SCHEMA_VERSION {
        return VecDeque::new();
    }

    let blob_dir = blob_dir_for(path);
    file.entries
        .into_iter()
        .filter_map(|entry| entry.into_history_item(&blob_dir))
        .take(max_pinned)
        .collect()
}

/// Writes atomically through a temporary file, then prunes the blob directory.
///
/// # Errors
///
/// Returns an error when the manifest or any blob cannot be written.
fn save_to_path(history: &VecDeque<HistoryItem>, path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let blob_dir = blob_dir_for(path);
    let mut blob_files_to_keep = HashSet::new();
    let entries = history
        .iter()
        .filter(|item| item.pinned)
        .take(AppSettings::MAX_PINNED)
        .enumerate()
        .map(|(idx, item)| entry_to_persisted(item, idx, &blob_dir, &mut blob_files_to_keep))
        .collect::<io::Result<Vec<_>>>()?;

    let file = PinnedHistoryFile {
        schema_version: SCHEMA_VERSION,
        entries,
    };
    let serialized = toml::to_string_pretty(&file).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("failed to serialize pinned history: {err}"),
        )
    })?;

    let tmp_path = temp_path_for(path);
    fs::write(&tmp_path, serialized)?;
    fs::rename(&tmp_path, path)?;
    cleanup_blob_dir(&blob_dir, &blob_files_to_keep)?;

    Ok(())
}

fn entry_to_persisted(
    item: &HistoryItem,
    idx: usize,
    blob_dir: &Path,
    blob_files_to_keep: &mut HashSet<String>,
) -> io::Result<PersistedEntry> {
    match &item.entry {
        ClipboardEntry::Text(text) => Ok(PersistedEntry {
            kind: PersistedEntryKind::Text,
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
            fs::create_dir_all(blob_dir)?;

            let bytes_file = image_bytes_file_name(idx, *hash, bytes.len());
            fs::write(blob_dir.join(&bytes_file), bytes)?;
            blob_files_to_keep.insert(bytes_file.clone());

            let thumbnail_file = if let Some(thumbnail_png) = thumbnail_png {
                let thumbnail_file = image_thumbnail_file_name(idx, *hash);
                fs::write(blob_dir.join(&thumbnail_file), thumbnail_png)?;
                blob_files_to_keep.insert(thumbnail_file.clone());
                Some(thumbnail_file)
            } else {
                None
            };

            Ok(PersistedEntry {
                kind: PersistedEntryKind::Image,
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

impl PersistedEntry {
    fn into_history_item(self, blob_dir: &Path) -> Option<HistoryItem> {
        match self.kind {
            PersistedEntryKind::Text => Some(HistoryItem {
                entry: ClipboardEntry::Text(self.text?),
                pinned: true,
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
                    pinned: true,
                })
            }
        }
    }
}

fn pinned_history_path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("CLIPPY_LAND_PINNED_HISTORY") {
        let path = PathBuf::from(explicit);
        if !path.as_os_str().is_empty() {
            return Some(path);
        }
    }

    default_pinned_history_path()
}

#[cfg(test)]
fn default_pinned_history_path() -> Option<PathBuf> {
    None
}

#[cfg(not(test))]
fn default_pinned_history_path() -> Option<PathBuf> {
    let state_dir = std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state"))
        })?;

    Some(state_dir.join(STATE_DIR_NAME).join(MANIFEST_FILE_NAME))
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
        .unwrap_or("pinned-history");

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

/// Staging file `save_to_path` renames over `path`.
#[must_use]
fn temp_path_for(path: &Path) -> PathBuf {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or(MANIFEST_FILE_NAME);

    parent.join(format!(".{file_name}.tmp"))
}

/// Blob file name of the image at `idx`: position, content hash, and length.
#[must_use]
fn image_bytes_file_name(idx: usize, hash: u64, bytes_len: usize) -> String {
    format!("entry-{idx:04}-{hash:016x}-{bytes_len}.bin")
}

/// Thumbnail file name of the image at `idx`.
#[must_use]
fn image_thumbnail_file_name(idx: usize, hash: u64) -> String {
    format!("entry-{idx:04}-{hash:016x}-thumbnail.png")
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
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_manifest_path(test_name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after unix epoch")
            .as_nanos();
        std::env::temp_dir()
            .join(format!("clippy-land-{test_name}-{unique}"))
            .join("pinned-history.toml")
    }

    fn text_item(text: &str, pinned: bool) -> HistoryItem {
        HistoryItem {
            entry: ClipboardEntry::Text(text.to_string()),
            pinned,
        }
    }

    fn image_item(hash: u64, pinned: bool) -> HistoryItem {
        HistoryItem {
            entry: ClipboardEntry::Image {
                mime: "image/png".to_string(),
                bytes: vec![1, 2, 3, 4, 5].into(),
                hash,
                thumbnail_png: Some(vec![137, 80, 78, 71].into()),
            },
            pinned,
        }
    }

    #[test]
    fn save_and_load_round_trip_keeps_only_pinned_entries() {
        let path = unique_manifest_path("round-trip");
        let mut history = VecDeque::new();
        history.push_back(text_item("saved text", true));
        history.push_back(text_item("regular text", false));
        history.push_back(image_item(0xfeed_beef, true));

        save_to_path(&history, &path).expect("pinned history should save");

        let loaded = load_from_path(&path, AppSettings::MAX_PINNED);
        assert_eq!(loaded.len(), 2);
        assert!(loaded.iter().all(|item| item.pinned));

        match &loaded[0].entry {
            ClipboardEntry::Text(text) => assert_eq!(text, "saved text"),
            ClipboardEntry::Image { .. } => panic!("expected text entry"),
        }

        match &loaded[1].entry {
            ClipboardEntry::Image {
                mime,
                bytes,
                hash,
                thumbnail_png,
            } => {
                assert_eq!(mime, "image/png");
                assert_eq!(bytes.as_ref(), &[1, 2, 3, 4, 5]);
                assert_eq!(*hash, 0xfeed_beef);
                assert_eq!(thumbnail_png.as_deref(), Some(&[137, 80, 78, 71][..]));
            }
            ClipboardEntry::Text(_) => panic!("expected image entry"),
        }

        let raw = fs::read_to_string(&path).expect("manifest should be readable");
        assert!(!raw.contains("regular text"));

        let _ = fs::remove_dir_all(path.parent().expect("manifest has parent"));
    }

    #[test]
    fn load_caps_entries_to_current_max_pinned() {
        let path = unique_manifest_path("cap");
        let mut history = VecDeque::new();
        history.push_back(text_item("a", true));
        history.push_back(text_item("b", true));

        save_to_path(&history, &path).expect("pinned history should save");

        let loaded = load_from_path(&path, 1);
        assert_eq!(loaded.len(), 1);
        match &loaded[0].entry {
            ClipboardEntry::Text(text) => assert_eq!(text, "a"),
            ClipboardEntry::Image { .. } => panic!("expected text entry"),
        }

        let _ = fs::remove_dir_all(path.parent().expect("manifest has parent"));
    }

    #[test]
    fn save_empty_pinned_history_removes_stale_blob_dir() {
        let path = unique_manifest_path("empty");
        let mut history = VecDeque::new();
        history.push_back(image_item(0xabc, true));
        save_to_path(&history, &path).expect("initial pinned history should save");
        assert!(blob_dir_for(&path).exists());

        history.clear();
        save_to_path(&history, &path).expect("empty pinned history should save");

        assert!(!blob_dir_for(&path).exists());
        let loaded = load_from_path(&path, AppSettings::MAX_PINNED);
        assert!(loaded.is_empty());

        let _ = fs::remove_dir_all(path.parent().expect("manifest has parent"));
    }

    #[test]
    fn load_skips_missing_image_blob_and_keeps_later_valid_pin() {
        let path = unique_manifest_path("missing-blob");
        let mut history = VecDeque::new();
        history.push_back(image_item(0xdef, true));
        history.push_back(text_item("still saved", true));

        save_to_path(&history, &path).expect("pinned history should save");
        fs::remove_dir_all(blob_dir_for(&path)).expect("blob dir should be removable");

        let loaded = load_from_path(&path, 1);
        assert_eq!(loaded.len(), 1);
        match &loaded[0].entry {
            ClipboardEntry::Text(text) => assert_eq!(text, "still saved"),
            ClipboardEntry::Image { .. } => panic!("missing image blob should be skipped"),
        }

        let _ = fs::remove_dir_all(path.parent().expect("manifest has parent"));
    }
}

#[cfg(test)]
mod edge_case_tests {
    use super::*;
    use crate::app::pinned_history::tests_support::unique_manifest_path;
    use bytes::Bytes;

    fn text_item(text: &str) -> HistoryItem {
        HistoryItem {
            entry: ClipboardEntry::Text(text.to_string()),
            pinned: true,
        }
    }

    fn image_item(hash: u64, thumbnail: Option<Vec<u8>>) -> HistoryItem {
        HistoryItem {
            entry: ClipboardEntry::Image {
                mime: "image/png".to_string(),
                bytes: Bytes::from_static(&[1, 2, 3, 4]),
                hash,
                thumbnail_png: thumbnail.map(Bytes::from),
            },
            pinned: true,
        }
    }

    fn manifest_toml(path: &Path, extra: &str) -> String {
        let blob_dir = blob_dir_for(path);
        std::fs::create_dir_all(&blob_dir).unwrap();
        std::fs::write(
            blob_dir.join("entry-0000-00000000000000aa-4.bin"),
            [1, 2, 3, 4],
        )
        .unwrap();
        format!(
            "schema_version = 1\n[[entries]]\nkind = \"image\"\nmime = \"image/png\"\nhash = 170\nbytes_len = 4\nbytes_file = \"entry-0000-00000000000000aa-4.bin\"\n{extra}\n"
        )
    }

    #[test]
    fn load_returns_empty_for_schema_mismatch_and_corrupt_manifests() {
        let path = unique_manifest_path("schema-mismatch");
        std::fs::write(&path, "schema_version = 2\nentries = []\n").unwrap();
        assert!(load_from_path(&path, 10).is_empty());

        std::fs::write(&path, "not = [valid toml").unwrap();
        assert!(load_from_path(&path, 10).is_empty());

        std::fs::write(&path, "schema_version = 1\n").unwrap();
        assert!(load_from_path(&path, 10).is_empty());

        assert!(load_from_path(&path.with_extension("missing"), 10).is_empty());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn load_rejects_blob_paths_that_escape_the_blob_directory() {
        let path = unique_manifest_path("traversal");
        std::fs::write(&path, manifest_toml(&path, "")).unwrap();
        let raw = fs::read_to_string(&path).unwrap();
        let outside = path.parent().unwrap().join("outside.bin");
        std::fs::write(&outside, [1, 2, 3, 4]).unwrap();

        let manifest_with_escape =
            raw.replace("entry-0000-00000000000000aa-4.bin", "../outside.bin");
        std::fs::write(&path, &manifest_with_escape).unwrap();
        assert!(
            load_from_path(&path, 10).is_empty(),
            "{manifest_with_escape}"
        );

        let absolute = raw.replace(
            "entry-0000-00000000000000aa-4.bin",
            outside.to_str().unwrap(),
        );
        std::fs::write(&path, &absolute).unwrap();
        assert!(load_from_path(&path, 10).is_empty());

        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn load_skips_entries_with_missing_fields_or_wrong_blob_length() {
        let path = unique_manifest_path("missing-fields");
        std::fs::write(
            &path,
            "schema_version = 1\n[[entries]]\nkind = \"text\"\ntext = \"ok\"\n\n[[entries]]\nkind = \"text\"\n\n[[entries]]\nkind = \"image\"\nmime = \"image/png\"\nhash = 1\nbytes_len = 4\n",
        )
        .unwrap();
        let loaded = load_from_path(&path, 10);
        assert_eq!(loaded.len(), 1);

        let wrong_length = manifest_toml(&path, "").replace("bytes_len = 4", "bytes_len = 5");
        std::fs::write(&path, wrong_length).unwrap();
        assert!(
            load_from_path(&path, 10).is_empty(),
            "blob length must match the manifest"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn load_tolerates_a_missing_thumbnail_file() {
        let path = unique_manifest_path("missing-thumbnail");
        std::fs::write(
            &path,
            manifest_toml(
                &path,
                "thumbnail_file = \"entry-0000-00000000000000aa-thumbnail.png\"\n",
            ),
        )
        .unwrap();

        let loaded = load_from_path(&path, 10);
        match &loaded[0].entry {
            ClipboardEntry::Image { thumbnail_png, .. } => assert!(thumbnail_png.is_none()),
            ClipboardEntry::Text(_) => panic!("expected image entry"),
        }
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn save_removes_stale_blobs_but_keeps_files_still_referenced() {
        let path = unique_manifest_path("blob-cleanup");
        let blob_dir = blob_dir_for(&path);
        std::fs::create_dir_all(&blob_dir).unwrap();
        std::fs::write(blob_dir.join("entry-0000-00000000000000ff-4.bin"), [9]).unwrap();
        std::fs::create_dir_all(blob_dir.join("stale-dir")).unwrap();
        std::fs::write(blob_dir.join("stale-dir/old.bin"), [8]).unwrap();
        let mut history = VecDeque::new();
        history.push_back(image_item(0xaa, Some(vec![1, 2, 3])));

        save_to_path(&history, &path).unwrap();

        let mut kept: Vec<String> = std::fs::read_dir(&blob_dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        kept.sort();
        assert_eq!(
            kept,
            vec![
                "entry-0000-00000000000000aa-4.bin".to_string(),
                "entry-0000-00000000000000aa-thumbnail.png".to_string(),
            ]
        );
        assert_eq!(load_from_path(&path, 10).len(), 1);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn save_caps_persisted_pins_at_the_global_maximum() {
        let path = unique_manifest_path("cap");
        let mut history = VecDeque::new();
        for i in 0..(AppSettings::MAX_PINNED + 3) {
            history.push_back(text_item(&format!("pin {i}")));
        }

        save_to_path(&history, &path).unwrap();

        let file: PinnedHistoryFile = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(file.entries.len(), AppSettings::MAX_PINNED);
        assert_eq!(file.entries[0].text.as_deref(), Some("pin 0"));
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn path_helpers_are_stable() {
        let path = Path::new("/state/clippy-land/pinned-history.toml");
        assert_eq!(
            blob_dir_for(path),
            PathBuf::from("/state/clippy-land/pinned-history.blobs")
        );
        assert_eq!(
            temp_path_for(path),
            PathBuf::from("/state/clippy-land/.pinned-history.toml.tmp")
        );
        assert_eq!(
            image_bytes_file_name(7, 0xabc, 12),
            "entry-0007-0000000000000abc-12.bin"
        );
        assert_eq!(
            image_thumbnail_file_name(7, 0xabc),
            "entry-0007-0000000000000abc-thumbnail.png"
        );
        assert_eq!(
            safe_blob_path(Path::new("/b"), "ok.bin"),
            Some(PathBuf::from("/b/ok.bin"))
        );
        assert_eq!(safe_blob_path(Path::new("/b"), "../escape.bin"), None);
        assert_eq!(safe_blob_path(Path::new("/b"), "dir/file.bin"), None);
        assert_eq!(safe_blob_path(Path::new("/b"), ""), None);
    }
}

#[cfg(test)]
mod tests_support {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    pub(super) fn unique_manifest_path(test_name: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock should be after unix epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("clippy-land-{test_name}-{unique}"));
        std::fs::create_dir_all(&dir).expect("test directory should be creatable");
        dir.join("pinned-history.toml")
    }
}

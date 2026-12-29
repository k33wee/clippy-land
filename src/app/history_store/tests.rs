use super::*;
use std::time::{SystemTime, UNIX_EPOCH};

fn unique_manifest_path(test_name: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock should be after unix epoch")
        .as_nanos();
    let dir = std::env::temp_dir()
        .join(format!("clippy-land-history-{test_name}-{unique}"))
        .join("state");
    std::fs::create_dir_all(&dir).expect("test directory should be creatable");
    dir.join("history.toml")
}

fn text_item(text: &str, pinned: bool) -> HistoryItem {
    HistoryItem {
        entry: ClipboardEntry::Text(text.to_string()),
        pinned,
    }
}

fn image_item(hash: u64, pinned: bool, thumbnail: Option<Vec<u8>>) -> HistoryItem {
    HistoryItem {
        entry: ClipboardEntry::Image {
            mime: "image/png".to_string(),
            bytes: vec![1, 2, 3, 4, 5].into(),
            hash,
            thumbnail_png: thumbnail.map(Into::into),
        },
        pinned,
    }
}

fn settings(persist_history: bool, max_history: usize, max_pinned: usize) -> AppSettings {
    AppSettings {
        persist_history,
        max_history,
        max_pinned,
        ..AppSettings::default()
    }
    .normalized()
}

fn texts(history: &VecDeque<HistoryItem>) -> Vec<String> {
    history
        .iter()
        .map(|item| match &item.entry {
            ClipboardEntry::Text(text) => text.clone(),
            ClipboardEntry::Image { .. } => "<image>".to_string(),
        })
        .collect()
}

fn blob_names(manifest: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(blob_dir_for(manifest))
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    names
}

fn save_and_load(
    history: &VecDeque<HistoryItem>,
    keep_unpinned: bool,
    settings: &AppSettings,
) -> (PathBuf, VecDeque<HistoryItem>) {
    let path = unique_manifest_path("round-trip");
    save_to_path(history, keep_unpinned, &path).expect("history should save");
    let loaded = load_manifest(&path, settings).expect("saved history should load");
    (path, loaded.history)
}

#[test]
fn saves_pinned_and_unpinned_entries_and_loads_them_back_in_order() {
    let mut history = VecDeque::new();
    history.push_back(text_item("pinned note", true));
    history.push_back(text_item("recent note", false));
    history.push_back(image_item(0xfeed_beef, false, Some(vec![137, 80, 78, 71])));
    history.push_back(image_item(0xabc, true, None));

    let (path, loaded) = save_and_load(&history, true, &settings(true, 200, 20));

    assert_eq!(texts(&loaded), texts(&history));
    let pinned: Vec<bool> = loaded.iter().map(|item| item.pinned).collect();
    assert_eq!(pinned, [true, false, false, true]);
    match &loaded[2].entry {
        ClipboardEntry::Image {
            bytes,
            hash,
            thumbnail_png,
            ..
        } => {
            assert_eq!(bytes.as_ref(), &[1, 2, 3, 4, 5]);
            assert_eq!(*hash, 0xfeed_beef);
            assert_eq!(thumbnail_png.as_deref(), Some(&[137, 80, 78, 71][..]));
        }
        ClipboardEntry::Text(_) => panic!("expected image entry"),
    }

    let raw = fs::read_to_string(&path).unwrap();
    assert!(raw.contains("schema_version = 2"));
    assert!(raw.contains("pinned = true"));
    assert!(raw.contains("pinned = false"));
    assert_eq!(
        blob_names(&path),
        vec![
            "0000000000000abc-5.bin".to_string(),
            "00000000feedbeef-5.bin".to_string(),
            "00000000feedbeef-thumbnail.png".to_string(),
        ]
    );

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn without_unpinned_entries_only_pins_are_saved_and_their_blobs_stay() {
    let path = unique_manifest_path("pins-only");
    let mut history = VecDeque::new();
    history.push_back(image_item(0xfeed_beef, true, None));
    history.push_back(text_item("not kept", false));
    history.push_back(image_item(0xabc, false, None));
    save_to_path(&history, true, &path).unwrap();
    assert_eq!(blob_names(&path).len(), 2);

    save_to_path(&history, false, &path).expect("pins-only history should save");

    let raw = fs::read_to_string(&path).unwrap();
    assert!(!raw.contains("not kept"));
    let loaded = load_manifest(&path, &settings(true, 200, 20))
        .unwrap()
        .history;
    assert_eq!(loaded.len(), 1);
    assert_eq!(
        blob_names(&path),
        vec!["00000000feedbeef-5.bin".to_string()]
    );

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn load_drops_unpinned_entries_while_the_setting_is_off() {
    let mut history = VecDeque::new();
    history.push_back(text_item("pinned note", true));
    history.push_back(text_item("recent note", false));
    let (path, _) = save_and_load(&history, true, &settings(true, 200, 20));

    let loaded = load_manifest(&path, &settings(false, 200, 20)).unwrap();

    assert_eq!(texts(&loaded.history), vec!["pinned note"]);
    // The disk still holds more than the settings keep: the caller saves again.
    assert!(loaded.unsaved);

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn load_unpins_entries_beyond_the_pin_limit() {
    let mut history = VecDeque::new();
    for index in 0..5 {
        history.push_back(text_item(&format!("pin {index}"), true));
    }
    for index in 0..5 {
        history.push_back(text_item(&format!("recent {index}"), false));
    }

    let (path, loaded) = save_and_load(&history, true, &settings(true, 30, 2));

    let pinned = loaded.iter().filter(|item| item.pinned).count();
    assert_eq!(pinned, 2);
    assert_eq!(loaded.len(), 10);
    // Pins beyond the limit stay, in their place, as unpinned entries.
    assert_eq!(texts(&loaded)[..4], ["pin 0", "pin 1", "pin 2", "pin 3"]);

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn load_keeps_the_newest_entries_within_the_history_limit() {
    let path = unique_manifest_path("history-limit");
    let mut manifest = String::from("schema_version = 2\n");
    for index in 0..35 {
        manifest.push_str(&format!(
            "[[entries]]\nkind = \"text\"\npinned = {}\ntext = \"entry {index}\"\n",
            index < 2
        ));
    }
    fs::write(&path, manifest).unwrap();

    let loaded = load_manifest(&path, &settings(true, 30, 20)).unwrap();

    assert_eq!(loaded.history.len(), 30);
    assert_eq!(
        texts(&loaded.history)[..3],
        ["entry 0", "entry 1", "entry 2"]
    );
    assert_eq!(texts(&loaded.history)[29], "entry 29");
    assert!(loaded.unsaved, "the trimmed entries are removed from disk");

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn blobs_are_written_once_however_often_the_history_changes() {
    let path = unique_manifest_path("write-once");
    let mut history = VecDeque::new();
    history.push_back(image_item(0xfeed_beef, false, Some(vec![1])));
    save_to_path(&history, true, &path).unwrap();
    let blob = blob_dir_for(&path).join("00000000feedbeef-5.bin");
    // A blob nobody may write any more: a second save must leave it alone.
    let mut permissions = fs::metadata(&blob).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut permissions, 0o444);
    fs::set_permissions(&blob, permissions).unwrap();

    history.push_front(text_item("newer", false));
    save_to_path(&history, true, &path).expect("unchanged blobs are not rewritten");
    assert_eq!(fs::read(&blob).unwrap(), [1, 2, 3, 4, 5]);

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn history_and_blobs_are_readable_by_the_owner_only() {
    use std::os::unix::fs::PermissionsExt;

    let path = unique_manifest_path("private");
    let mut history = VecDeque::new();
    history.push_back(image_item(0xfeed_beef, false, Some(vec![1])));
    save_to_path(&history, true, &path).unwrap();

    let mode = |file: &Path| fs::metadata(file).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&path), 0o600);
    assert_eq!(
        mode(&blob_dir_for(&path).join("00000000feedbeef-5.bin")),
        0o600
    );
    assert_eq!(mode(&blob_dir_for(&path)), 0o700);

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn manifest_of_the_pinned_only_versions_loads_with_every_entry_pinned() {
    let path = unique_manifest_path("pinned-only-manifest");
    let legacy = r#"
schema_version = 1

[[entries]]
kind = "text"
text = "old pin"

[[entries]]
kind = "image"
mime = "image/png"
hash = 170
bytes_len = 5
bytes_file = "00000000000000aa-5.bin"
"#;
    fs::write(&path, legacy.trim_start()).unwrap();
    fs::create_dir_all(blob_dir_for(&path)).unwrap();
    fs::write(
        blob_dir_for(&path).join("00000000000000aa-5.bin"),
        [1, 2, 3, 4, 5],
    )
    .unwrap();

    let loaded = load_manifest(&path, &settings(true, 200, 20)).unwrap();

    assert_eq!(loaded.history.len(), 2);
    assert!(loaded.history.iter().all(|item| item.pinned));
    // Still in the old format, but as the settings want it.
    assert!(!loaded.unsaved);

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn load_returns_empty_for_unknown_schemas_and_corrupt_manifests() {
    let path = unique_manifest_path("unusable");
    for raw in [
        "schema_version = 3\nentries = []\n",
        "schema_version = 99\n",
        "not = [valid toml",
        "schema_version = 2\n",
        "",
    ] {
        fs::write(&path, raw).unwrap();
        let loaded = load_manifest(&path, &settings(true, 200, 20)).unwrap_or_default();
        assert!(loaded.history.is_empty(), "{raw}");
    }

    assert!(load_manifest(&path.with_extension("missing"), &AppSettings::default()).is_none());

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn load_rejects_blob_paths_that_escape_the_blob_directory() {
    let path = unique_manifest_path("traversal");
    let blob_dir = blob_dir_for(&path);
    fs::create_dir_all(&blob_dir).unwrap();
    fs::write(blob_dir.join("00000000000000aa-5.bin"), [1, 2, 3, 4]).unwrap();
    let manifest = "schema_version = 2\n[[entries]]\nkind = \"image\"\nmime = \"image/png\"\nhash = 170\nbytes_len = 4\nbytes_file = \"00000000000000aa-5.bin\"\n";

    let outside = path.parent().unwrap().join("outside.bin");
    fs::write(&outside, [1, 2, 3, 4]).unwrap();
    let escaping = manifest.replace("00000000000000aa-5.bin", "../outside.bin");
    fs::write(&path, &escaping).unwrap();
    assert!(
        load_manifest(&path, &settings(true, 200, 20))
            .unwrap()
            .history
            .is_empty()
    );

    let absolute = manifest.replace("00000000000000aa-5.bin", outside.to_str().unwrap());
    fs::write(&path, &absolute).unwrap();
    assert!(
        load_manifest(&path, &settings(true, 200, 20))
            .unwrap()
            .history
            .is_empty()
    );

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn load_skips_entries_with_missing_fields_or_wrong_blob_length() {
    let path = unique_manifest_path("missing-fields");
    fs::write(
        &path,
        "schema_version = 2\n[[entries]]\nkind = \"text\"\ntext = \"ok\"\npinned = true\n\n[[entries]]\nkind = \"text\"\n\n[[entries]]\nkind = \"image\"\nmime = \"image/png\"\nhash = 1\nbytes_len = 4\n",
    )
    .unwrap();
    let loaded = load_manifest(&path, &settings(true, 200, 20)).unwrap();
    assert_eq!(texts(&loaded.history), vec!["ok"]);
    assert!(loaded.unsaved, "what was dropped must be saved");

    let blob_dir = blob_dir_for(&path);
    fs::create_dir_all(&blob_dir).unwrap();
    fs::write(blob_dir.join("00000000000000aa-4.bin"), [1, 2, 3, 4]).unwrap();
    let wrong_length = "schema_version = 2\n[[entries]]\nkind = \"image\"\nmime = \"image/png\"\nhash = 170\nbytes_len = 5\nbytes_file = \"00000000000000aa-4.bin\"\n";
    fs::write(&path, wrong_length).unwrap();
    assert!(
        load_manifest(&path, &settings(true, 200, 20))
            .unwrap()
            .history
            .is_empty(),
        "blob length must match the manifest"
    );

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn load_tolerates_a_missing_thumbnail_file() {
    let path = unique_manifest_path("missing-thumbnail");
    let blob_dir = blob_dir_for(&path);
    fs::create_dir_all(&blob_dir).unwrap();
    fs::write(blob_dir.join("00000000000000aa-4.bin"), [1, 2, 3, 4]).unwrap();
    fs::write(
        &path,
        "schema_version = 2\n[[entries]]\nkind = \"image\"\nmime = \"image/png\"\nhash = 170\nbytes_len = 4\nbytes_file = \"00000000000000aa-4.bin\"\nthumbnail_file = \"00000000000000aa-thumbnail.png\"\n",
    )
    .unwrap();

    let loaded = load_manifest(&path, &settings(true, 200, 20))
        .unwrap()
        .history;
    match &loaded[0].entry {
        ClipboardEntry::Image { thumbnail_png, .. } => assert!(thumbnail_png.is_none()),
        ClipboardEntry::Text(_) => panic!("expected image entry"),
    }

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn save_removes_stale_blobs_but_keeps_files_still_referenced() {
    let path = unique_manifest_path("blob-cleanup");
    let blob_dir = blob_dir_for(&path);
    fs::create_dir_all(&blob_dir).unwrap();
    fs::write(blob_dir.join("00000000000000ff-4.bin"), [9]).unwrap();
    fs::create_dir_all(blob_dir.join("stale-dir")).unwrap();
    fs::write(blob_dir.join("stale-dir/old.bin"), [8]).unwrap();
    let mut history = VecDeque::new();
    history.push_back(image_item(0xaa, true, Some(vec![1, 2, 3])));

    save_to_path(&history, true, &path).unwrap();

    assert_eq!(
        blob_names(&path),
        vec![
            "00000000000000aa-5.bin".to_string(),
            "00000000000000aa-thumbnail.png".to_string(),
        ]
    );
    assert_eq!(
        load_manifest(&path, &settings(true, 200, 20))
            .unwrap()
            .history
            .len(),
        1
    );

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn saving_an_empty_history_removes_the_blob_dir() {
    let path = unique_manifest_path("empty");
    let mut history = VecDeque::new();
    history.push_back(image_item(0xabc, true, None));
    save_to_path(&history, true, &path).unwrap();
    assert!(blob_dir_for(&path).exists());

    history.clear();
    save_to_path(&history, true, &path).unwrap();

    assert!(!blob_dir_for(&path).exists());
    assert!(
        load_manifest(&path, &settings(true, 200, 20))
            .unwrap()
            .history
            .is_empty()
    );

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn remove_pinned_only_manifest_deletes_the_manifest_and_its_blobs() {
    let path = unique_manifest_path("remove-legacy");
    fs::create_dir_all(blob_dir_for(&path)).unwrap();
    fs::write(blob_dir_for(&path).join("blob.bin"), [1]).unwrap();

    remove_pinned_only_manifest(&path);
    // Nothing left, and calling it again is harmless.
    remove_pinned_only_manifest(&path);

    assert!(!path.exists());
    assert!(!blob_dir_for(&path).exists());

    let _ = fs::remove_dir_all(path.parent().unwrap().parent().unwrap());
}

#[test]
fn path_helpers_are_stable() {
    let path = Path::new("/state/clippy-land/history.toml");
    assert_eq!(
        blob_dir_for(path),
        PathBuf::from("/state/clippy-land/history.blobs")
    );
    assert_eq!(
        temp_path_for(path),
        PathBuf::from("/state/clippy-land/.history.toml.tmp")
    );
    assert_eq!(
        temp_path_for(Path::new("/b/0000000000000abc-12.bin")),
        PathBuf::from("/b/.0000000000000abc-12.bin.tmp")
    );
    assert_eq!(image_bytes_file_name(0xabc, 12), "0000000000000abc-12.bin");
    assert_eq!(
        image_thumbnail_file_name(0xabc),
        "0000000000000abc-thumbnail.png"
    );
    assert_eq!(
        safe_blob_path(Path::new("/b"), "ok.bin"),
        Some(PathBuf::from("/b/ok.bin"))
    );
    assert_eq!(safe_blob_path(Path::new("/b"), "../escape.bin"), None);
    assert_eq!(safe_blob_path(Path::new("/b"), "dir/file.bin"), None);
    assert_eq!(safe_blob_path(Path::new("/b"), ""), None);
}

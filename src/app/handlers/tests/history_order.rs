use super::*;
use std::collections::VecDeque;

fn item(entry: ClipboardEntry) -> HistoryItem {
    HistoryItem {
        entry,
        pinned: false,
    }
}

fn pinned(entry: ClipboardEntry) -> HistoryItem {
    HistoryItem {
        entry,
        pinned: true,
    }
}

#[test]
fn pinned_count_only_counts_pinned_entries() {
    let mut history = VecDeque::new();
    history.push_back(pinned(text_entry("a")));
    history.push_back(item(text_entry("b")));
    history.push_back(pinned(text_entry("c")));

    assert_eq!(history::pinned_count(&history), 2);
}

#[test]
fn insert_after_pins_places_new_entry_directly_after_pinned_prefix() {
    let mut history = VecDeque::new();
    history::insert_after_pins(&mut history, item(text_entry("first")));
    history::insert_after_pins(&mut history, pinned(text_entry("pinned")));
    history::insert_after_pins(&mut history, item(text_entry("second")));

    let texts: Vec<&str> = history.iter().map(item_text).collect();
    assert_eq!(texts, vec!["pinned", "second", "first"]);
    assert!(history[0].pinned);
    assert!(!history[1].pinned);
}

#[test]
fn insert_after_pins_with_no_pins_inserts_at_front() {
    let mut history = VecDeque::new();
    history.push_back(item(text_entry("old")));
    history::insert_after_pins(&mut history, item(text_entry("new")));

    assert_eq!(item_text(&history[0]), "new");
    assert_eq!(history.len(), 2);
}

#[test]
fn reconcile_limits_moves_stray_pinned_entries_back_to_the_top_in_order() {
    let mut history = VecDeque::new();
    history.push_back(item(text_entry("plain-1")));
    history.push_back(pinned(text_entry("pin-b")));
    history.push_back(item(text_entry("plain-2")));
    history.push_back(pinned(text_entry("pin-a")));
    let settings = test_settings(200, 20);

    history::reconcile_limits(&mut history, &settings);

    let texts: Vec<&str> = history.iter().map(item_text).collect();
    assert_eq!(texts, vec!["pin-b", "pin-a", "plain-1", "plain-2"]);
    assert!(history.iter().take(2).all(|it| it.pinned));
    assert!(history.iter().skip(2).all(|it| !it.pinned));
}

#[test]
fn toggle_pin_rejects_index_out_of_range_without_touching_history() {
    let mut history = VecDeque::new();
    history.push_back(item(text_entry("only")));
    let settings = test_settings(200, 20);

    assert!(!history::toggle_pin(&mut history, 1, &settings));
    assert!(!history::toggle_pin(&mut history, usize::MAX, &settings));
    assert_eq!(history.len(), 1);
    assert!(!history[0].pinned);
}

#[test]
fn ignore_rules_reject_whitespace_and_numeric_fragments_only() {
    assert!(history::should_ignore_clipboard_entry("   "));
    assert!(history::should_ignore_clipboard_entry("\n\t"));
    assert!(
        !history::should_ignore_clipboard_entry("12/03/2026"),
        "longer than 8 characters"
    );
    assert!(history::should_ignore_clipboard_entry("1/2/26"));
    assert!(history::should_ignore_clipboard_entry("1,5"));
    assert!(history::should_ignore_clipboard_entry("3.14"));
    assert!(history::should_ignore_clipboard_entry("12:30"));
    assert!(!history::should_ignore_clipboard_entry("123456789"));
    assert!(!history::should_ignore_clipboard_entry("12a"));
    assert!(!history::should_ignore_clipboard_entry("1.5 MB"));
    assert!(!history::should_ignore_clipboard_entry("hello world"));
}

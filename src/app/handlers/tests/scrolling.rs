use super::*;

#[test]
fn desired_scroll_y_moves_selection_into_visible_window() {
    let offset = scroll::desired_scroll_y(Some(0.4), Some(0.25), 19, 30);

    assert!(matches!(offset, Some(value) if (value - 0.7).abs() < 0.000_1));
}

#[test]
fn desired_scroll_y_skips_when_selection_is_already_centered() {
    let offset = scroll::desired_scroll_y(Some(0.42857143), Some(0.3), 13, 30);

    assert_eq!(offset, None);
}

#[test]
fn desired_scroll_y_falls_back_to_target_ratio_without_viewport() {
    let offset = scroll::desired_scroll_y(None, None, 5, 10);

    assert_eq!(offset, Some(0.55));
}

#[test]
fn desired_scroll_y_handles_small_and_degenerate_lists() {
    assert_eq!(scroll::desired_scroll_y(Some(0.0), Some(0.5), 0, 0), None);
    assert_eq!(scroll::desired_scroll_y(Some(0.0), Some(0.5), 0, 1), None);
}

#[test]
fn desired_scroll_y_centers_without_scrolling_when_everything_is_visible() {
    assert_eq!(scroll::desired_scroll_y(Some(0.0), Some(1.0), 4, 30), None);
    assert_eq!(
        scroll::desired_scroll_y(Some(0.0), Some(0.9995), 4, 30),
        None
    );
}

#[test]
fn desired_scroll_y_clamps_index_and_ratio_to_the_list() {
    let first = scroll::desired_scroll_y(None, None, 0, 10).expect("first row needs a target");
    assert!((first - 0.05).abs() < 0.000_001);

    let beyond = scroll::desired_scroll_y(None, None, 500, 10).expect("clamped row needs a target");
    assert!((beyond - 0.95).abs() < 0.000_001);
}

#[test]
fn desired_scroll_y_ignores_non_finite_viewport_values() {
    let offset = scroll::desired_scroll_y(Some(f32::NAN), Some(0.3), 3, 10);
    assert_eq!(offset, Some(0.35));
    let offset = scroll::desired_scroll_y(Some(0.2), Some(f32::INFINITY), 3, 10);
    assert_eq!(offset, Some(0.35));
}

#[test]
fn desired_scroll_y_scrolls_toward_a_selection_far_below_the_viewport() {
    let offset = scroll::desired_scroll_y(Some(0.0), Some(0.5), 9, 10).expect("needs a target");
    assert!((offset - 1.0).abs() < 0.000_001, "{offset}");
}

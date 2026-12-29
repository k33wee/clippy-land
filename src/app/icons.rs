//! Icon handles used by the popup and the panel, created once and reused.

use cosmic::widget;
use std::sync::LazyLock;

// Keep the panel indicator monochrome even when an icon theme supplies a raster
// fallback. The applet helper recolors this symbolic SVG for the panel theme.
static PANEL_ICON: LazyLock<widget::icon::Handle> = LazyLock::new(|| {
    widget::icon::from_svg_bytes(&include_bytes!("../../resources/icon.svg")[..]).symbolic(true)
});
static PRIVATE_ICON: LazyLock<widget::icon::Handle> = LazyLock::new(|| {
    widget::icon::from_svg_bytes(&include_bytes!("../../resources/private-symbolic.svg")[..])
        .symbolic(true)
});
static PREVIEW_ICON: LazyLock<widget::icon::Handle> = LazyLock::new(|| {
    widget::icon::from_svg_bytes(&include_bytes!("../../resources/preview-symbolic.svg")[..])
        .symbolic(true)
});
static PREVIEW_UNAVAILABLE_ICON: LazyLock<widget::icon::Handle> = LazyLock::new(|| {
    widget::icon::from_svg_bytes(
        &include_bytes!("../../resources/preview-unavailable-symbolic.svg")[..],
    )
    .symbolic(true)
});
static REMOVE_ICON: LazyLock<widget::icon::Handle> =
    LazyLock::new(|| symbolic_icon("edit-delete-symbolic"));
static PIN_ICON: LazyLock<widget::icon::Handle> = LazyLock::new(|| symbolic_icon("pin-symbolic"));
static SEARCH_ICON: LazyLock<widget::icon::Handle> =
    LazyLock::new(|| symbolic_icon("system-search-symbolic"));
static SETTINGS_ICON: LazyLock<widget::icon::Handle> =
    LazyLock::new(|| symbolic_icon("preferences-system-symbolic"));
static CLOSE_ICON: LazyLock<widget::icon::Handle> =
    LazyLock::new(|| symbolic_icon("window-close-symbolic"));

fn symbolic_icon(name: &str) -> widget::icon::Handle {
    widget::icon::from_name(name).handle()
}

/// Returns the shared handle for a symbolic icon, loading it on first use.
pub fn named_symbolic_icon(name: &str) -> widget::icon::Handle {
    match name {
        "edit-delete-symbolic" => REMOVE_ICON.clone(),
        "pin-symbolic" => PIN_ICON.clone(),
        "system-search-symbolic" => SEARCH_ICON.clone(),
        "preferences-system-symbolic" => SETTINGS_ICON.clone(),
        "window-close-symbolic" => CLOSE_ICON.clone(),
        _ => symbolic_icon(name),
    }
}

/// Monochrome indicator shown in the panel: a padlock while private mode
/// is on, so the paused state is visible without opening the popup.
pub fn panel_icon(private_mode: bool) -> widget::icon::Handle {
    if private_mode {
        PRIVATE_ICON.clone()
    } else {
        PANEL_ICON.clone()
    }
}

/// Glyph of the private mode switch in the popup header.
pub fn private_icon() -> widget::icon::Handle {
    PRIVATE_ICON.clone()
}

/// Icon of the row action that opens a preview.
pub fn preview_icon() -> widget::icon::Handle {
    PREVIEW_ICON.clone()
}

/// Icon of the preview slot of a row that has nothing to preview: the eye
/// with a slash, so it does not read as the preview button.
pub fn preview_unavailable_icon() -> widget::icon::Handle {
    PREVIEW_UNAVAILABLE_ICON.clone()
}

/// Icon of the row action that deletes an entry.
pub fn remove_icon() -> widget::icon::Handle {
    REMOVE_ICON.clone()
}

/// Icon of the row action that pins an entry.
pub fn pin_icon() -> widget::icon::Handle {
    PIN_ICON.clone()
}

/// Pinned variant uses the same symbolic icon; button styling controls visual emphasis.
pub fn pin_icon_pinned() -> widget::icon::Handle {
    PIN_ICON.clone()
}

/// Loads every popup icon before the first popup opens.
pub fn prewarm_popup_icons() {
    let _ = PANEL_ICON.clone();
    let _ = PREVIEW_ICON.clone();
    let _ = PREVIEW_UNAVAILABLE_ICON.clone();
    let _ = PRIVATE_ICON.clone();
    let _ = SETTINGS_ICON.clone();
    let _ = CLOSE_ICON.clone();
    let _ = SEARCH_ICON.clone();
    let _ = PIN_ICON.clone();
    let _ = REMOVE_ICON.clone();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_indicators_are_always_recolorable_svgs() {
        for icon in [
            panel_icon(false),
            preview_icon(),
            preview_unavailable_icon(),
        ] {
            assert!(icon.symbolic);
            assert!(matches!(icon.data, widget::icon::Data::Svg(_)));
        }
    }

    #[test]
    fn rows_without_a_preview_get_a_different_glyph_than_the_preview_button() {
        use std::hash::Hasher;
        let digest = |handle: &widget::icon::Handle| {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            std::hash::Hash::hash(handle, &mut hasher);
            hasher.finish()
        };
        let unavailable = preview_unavailable_icon();
        assert!(unavailable.symbolic);
        assert!(matches!(unavailable.data, widget::icon::Data::Svg(_)));
        assert_ne!(digest(&preview_icon()), digest(&unavailable));
    }

    #[test]
    fn private_mode_swaps_the_panel_indicator_for_the_bundled_padlock() {
        let private = panel_icon(true);
        assert!(private.symbolic);
        assert!(matches!(private.data, widget::icon::Data::Svg(_)));
        let digest = |handle: &widget::icon::Handle| {
            use std::hash::Hasher;
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            std::hash::Hash::hash(handle, &mut hasher);
            hasher.finish()
        };
        assert_eq!(digest(&panel_icon(true)), digest(&private_icon()));
        assert_ne!(digest(&panel_icon(false)), digest(&private_icon()));
    }
}

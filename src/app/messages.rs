use crate::services::clipboard;
use cosmic::iced::widget::scrollable;
use cosmic::iced::window::Id;

/// Messages emitted by the application and its widgets.
#[derive(Debug, Clone)]
pub enum Message {
    TogglePopup,
    /// Toggle popup triggered externally via the --toggle CLI flag.
    ToggleViaIpc,
    PopupClosed(Id),
    /// The surface of a popup we asked to destroy is really gone.
    PopupDestroyed(Id),
    /// Safety net: a popup waiting for its predecessor's surface gave up waiting.
    PendingOpenTimeout,
    PopupOpened(Id),
    PopupRedraw(Id),
    /// Sent when a window loses focus, used to close the layer surface popup.
    WindowUnfocused(Id),
    ClipboardChanged(clipboard::ClipboardEntry),
    ThumbnailDecodeReady {
        hash: u64,
        bytes_len: usize,
        generation: u64,
    },
    ThumbnailReady {
        hash: u64,
        bytes_len: usize,
        thumbnail: Option<clipboard::ClipboardThumbnail>,
    },
    ImageDimensionsReady {
        key: (u64, usize),
        dimensions: Option<(u32, u32)>,
    },
    TogglePin(usize),
    OpenPreview(usize),
    ClosePreview,
    ImagePreviewReady {
        key: (u64, usize),
        generation: u64,
        preview: Option<clipboard::ClipboardPreview>,
    },
    RemoveHistory(usize),
    ClearHistory,
    CopyFromHistory(usize),
    HoverEntry(Option<(usize, crate::app::model::FocusPart)>),
    HistoryScrolled(scrollable::Viewport),
    /// Search query changed — filters the visible history items.
    SearchChanged(String),
    ToggleSettingsPanel,
    ToggleAbout,
    /// Switch private mode on or off from the popup header.
    TogglePrivateMode,
    BackToHistory,
    OpenAboutLink(&'static str),
    SettingsMaxHistoryChanged(String),
    SettingsMaxPinnedChanged(String),
    SettingsMaxImageMibChanged(String),
    SettingsMaxImageDimensionChanged(String),
    /// Record new clipboard images.
    SettingsCaptureImagesToggled(bool),
    /// Record nothing until private mode is switched off.
    SettingsPrivateModeToggled(bool),
    /// Save the history between sessions, or only the pinned entries.
    SettingsPersistHistoryToggled(bool),
    /// Paste selected entries into the previously focused app.
    SettingsPasteOnActionToggled(bool),
    /// Close the clipboard popup after an entry action.
    SettingsClosePopupOnActionToggled(bool),
    ApplySettings,
    /// The background writer finished the save started for `revision`.
    HistoryPersisted {
        revision: u64,
        failed: bool,
    },
    /// Keyboard vertical navigation, resolved by current UI state.
    KeyboardNavigateUp,
    /// Keyboard vertical navigation, resolved by current UI state.
    KeyboardNavigateDown,
    /// Move sub-focus left (e.g., to actions)
    MoveFocusLeft,
    /// Move sub-focus right (e.g., to actions)
    MoveFocusRight,
    /// Activate the currently selected entry or focused control (Enter)
    ActivateSelection,
    /// Escape key behavior: close overlay first, then popup.
    EscapePressed,
    /// Debug IPC only: fill the slot with a summary of the model for the test
    /// that asked for it through `io.github.k33wee.ClippyLand.Debug`.
    DebugHistory(std::sync::Arc<std::sync::Mutex<Option<String>>>),
}

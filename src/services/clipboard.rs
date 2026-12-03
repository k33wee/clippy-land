//! Clipboard history capture: watching the selection, decoding images, and
//! owning the selection again when the user copies from the history.

mod image;
mod io;
mod model;
mod publisher;
mod uri;
mod watcher;

#[cfg(test)]
mod tests;

pub use model::{ClipboardEntry, ClipboardFingerprint, ClipboardPreview, ClipboardThumbnail};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// Image size limit applied until the settings are loaded, in bytes (8 MiB).
const DEFAULT_MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
const THUMBNAIL_SIZE_PX: u32 = 400;
const MAX_FULL_FRAME_THUMBNAIL_BYTES: u64 = 64 * 1024 * 1024;
/// Image dimension limit applied until the settings are loaded, in pixels.
const DEFAULT_MAX_IMAGE_DIMENSION_PX: u32 = 8192;

static CAPTURE_IMAGES: AtomicBool = AtomicBool::new(true);
static MAX_IMAGE_BYTES: AtomicUsize = AtomicUsize::new(DEFAULT_MAX_IMAGE_BYTES);
static MAX_IMAGE_DIMENSION_PX: AtomicU32 = AtomicU32::new(DEFAULT_MAX_IMAGE_DIMENSION_PX);

/// Enables or disables recording images copied to the clipboard.
pub fn configure_image_capture(enabled: bool) {
    CAPTURE_IMAGES.store(enabled, Ordering::Relaxed);
}

pub(super) fn capture_images() -> bool {
    CAPTURE_IMAGES.load(Ordering::Relaxed)
}

/// Applies the image size and dimension limits used for new clipboard images.
pub fn configure_limits(max_image_bytes: usize, max_image_dimension_px: u32) {
    MAX_IMAGE_BYTES.store(max_image_bytes, Ordering::Relaxed);
    MAX_IMAGE_DIMENSION_PX.store(max_image_dimension_px, Ordering::Relaxed);
}

pub(super) fn max_image_bytes() -> usize {
    MAX_IMAGE_BYTES.load(Ordering::Relaxed)
}

pub(super) fn max_image_dimension_px() -> u32 {
    MAX_IMAGE_DIMENSION_PX.load(Ordering::Relaxed)
}

/// Reads the current selection once; `None` when nothing usable is offered.
#[allow(dead_code)]
pub fn read_clipboard_entry() -> Option<ClipboardEntry> {
    io::read_clipboard_entry()
}

/// Reads the current selection as text; `None` when it is empty or too large.
#[allow(dead_code)]
pub fn read_clipboard_text() -> Option<String> {
    io::read_clipboard_text()
}

/// Reads the current selection as an image, images copied as file URIs included.
#[allow(dead_code)]
pub fn read_clipboard_image() -> Option<ClipboardEntry> {
    io::read_clipboard_image()
}

/// Owns the clipboard selection with `text`; returns whether it was accepted.
pub fn write_clipboard_text(text: &str) -> bool {
    io::write_clipboard_text(text)
}

/// Owns the clipboard selection with an image; returns whether it was accepted.
#[allow(dead_code)]
pub fn write_clipboard_image(mime: &str, bytes: &[u8]) -> bool {
    io::write_clipboard_image(mime, bytes)
}

/// Like [`write_clipboard_image`], taking ownership to avoid copying the image.
pub fn write_owned_clipboard_image(mime: String, bytes: bytes::Bytes) -> bool {
    io::write_owned_clipboard_image(mime, bytes)
}

/// Blocks the calling thread, sending every new clipboard selection to
/// `sender` until either the Wayland connection or the receiver goes away.
pub fn watch_clipboard(sender: tokio::sync::mpsc::Sender<ClipboardEntry>) {
    watcher::run(sender)
}

/// Decodes a history-row thumbnail; `None` when the image is unusable.
#[must_use]
pub fn make_thumbnail(mime: &str, bytes: &bytes::Bytes) -> Option<ClipboardThumbnail> {
    image::make_thumbnail(mime, bytes)
}

/// Decodes a larger preview, polling `cancelled` while decoding.
#[must_use]
pub fn make_preview(
    mime: &str,
    bytes: &bytes::Bytes,
    cancelled: impl Fn() -> bool,
) -> Option<ClipboardPreview> {
    image::make_image_preview(mime, bytes, 1600, &cancelled)
}

/// Reads the image header for its dimensions without decoding the pixels.
#[must_use]
pub fn image_dimensions(mime: &str, bytes: &[u8]) -> Option<(u32, u32)> {
    image::image_dimensions(mime, bytes)
}

pub(super) fn debug_log(message: impl std::fmt::Display) {
    if std::env::var_os("CLIPPY_LAND_DEBUG_CLIPBOARD").is_some() {
        crate::log_line!("[clippy-land] {message}");
    }
}

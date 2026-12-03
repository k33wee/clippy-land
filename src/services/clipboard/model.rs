//! Values that flow between the clipboard watcher, the history, and the UI.

use bytes::Bytes;

/// One clipboard selection as recorded in the history.
#[derive(Debug, Clone)]
pub enum ClipboardEntry {
    /// Plain text.
    Text(String),
    /// An encoded image, with an optional pre-rendered thumbnail.
    Image {
        /// MIME type of `bytes`, one of `image/png`, `image/jpeg`, `image/webp`.
        mime: String,
        /// The complete encoded image.
        bytes: Bytes,
        /// Hash of the MIME type and the bytes; identifies the image in caches.
        hash: u64,
        /// Small PNG shown in the history, decoded lazily.
        thumbnail_png: Option<Bytes>,
    },
}

/// A decoded image scaled down for display.
#[derive(Debug, Clone)]
pub struct ClipboardPreview {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Raw RGBA8 pixels, row-major.
    pub rgba: Bytes,
}

/// A history-row thumbnail plus its encoded form for persistence.
#[derive(Debug, Clone)]
pub struct ClipboardThumbnail {
    /// Width and height of the source image, before scaling.
    pub source_dimensions: (u32, u32),
    /// Thumbnail width in pixels.
    pub width: u32,
    /// Thumbnail height in pixels.
    pub height: u32,
    /// Raw RGBA8 pixels, row-major.
    pub rgba: Bytes,
    /// The same pixels encoded as PNG.
    pub png: Bytes,
}

impl ClipboardEntry {
    /// Returns a cheap identity for change detection that ignores thumbnails.
    #[must_use]
    pub fn fingerprint(&self) -> ClipboardFingerprint {
        match self {
            ClipboardEntry::Text(text) => ClipboardFingerprint::Text(text.clone()),
            ClipboardEntry::Image {
                mime,
                bytes,
                hash,
                thumbnail_png: _,
            } => ClipboardFingerprint::Image {
                mime: mime.clone(),
                bytes_len: bytes.len(),
                hash: *hash,
            },
        }
    }
}

impl PartialEq for ClipboardEntry {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (ClipboardEntry::Text(a), ClipboardEntry::Text(b)) => a == b,
            (
                ClipboardEntry::Image {
                    mime: am,
                    bytes: ab,
                    hash: ah,
                    ..
                },
                ClipboardEntry::Image {
                    mime: bm,
                    bytes: bb,
                    hash: bh,
                    ..
                },
            ) => ah == bh && am == bm && ab.len() == bb.len(),
            _ => false,
        }
    }
}

impl Eq for ClipboardEntry {}

/// Identity of a [`ClipboardEntry`], used to ignore repeated selections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardFingerprint {
    /// Text content.
    Text(String),
    /// Image MIME type, byte length, and content hash.
    Image {
        /// MIME type of the image.
        mime: String,
        /// Encoded length in bytes.
        bytes_len: usize,
        /// Content hash.
        hash: u64,
    },
}

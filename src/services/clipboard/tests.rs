use super::image::{clipboard_entry_from_image_bytes, clipboard_entry_from_image_path};
use super::uri::parse_first_local_path_from_uri_list;
use super::*;
use ::image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use std::io::Cursor;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn image_entry(
    mime: &str,
    bytes: Vec<u8>,
    hash: u64,
    thumbnail_png: Option<Vec<u8>>,
) -> ClipboardEntry {
    ClipboardEntry::Image {
        mime: mime.to_string(),
        bytes: bytes.into(),
        hash,
        thumbnail_png: thumbnail_png.map(Into::into),
    }
}

#[test]
fn text_fingerprint_matches_text_content() {
    let entry = ClipboardEntry::Text("hello".to_string());
    assert_eq!(
        entry.fingerprint(),
        ClipboardFingerprint::Text("hello".to_string())
    );
}

#[test]
fn image_fingerprint_tracks_mime_hash_and_length() {
    let entry = image_entry("image/png", vec![1, 2, 3, 4], 99, None);
    assert_eq!(
        entry.fingerprint(),
        ClipboardFingerprint::Image {
            mime: "image/png".to_string(),
            bytes_len: 4,
            hash: 99,
        }
    );
}

#[test]
fn image_equality_uses_hash_mime_and_length() {
    let a = image_entry("image/png", vec![1, 2, 3], 7, None);
    let b = image_entry("image/png", vec![9, 8, 7], 7, Some(vec![0, 1, 2]));
    let c = image_entry("image/png", vec![9, 8], 7, None);
    let d = image_entry("image/png", vec![9, 8, 7], 8, None);

    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_ne!(a, d);
}

#[test]
fn parses_first_local_file_uri() {
    let list = "# comment\n\nfile:///tmp/hello%20world.png\nfile:///tmp/second.jpg\n";
    let parsed = parse_first_local_path_from_uri_list(list).expect("first path should parse");
    assert_eq!(parsed, PathBuf::from("/tmp/hello world.png"));
}

#[test]
fn creates_image_entry_from_local_file_path() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time should be after unix epoch")
        .as_nanos();
    let path = std::env::temp_dir().join(format!("clippy-land-test-{unique}.png"));

    let img = RgbaImage::from_pixel(2, 2, Rgba([0, 255, 0, 255]));
    DynamicImage::ImageRgba8(img)
        .save_with_format(&path, ImageFormat::Png)
        .expect("test image should save");

    let entry = clipboard_entry_from_image_path(&path).expect("image entry should be created");
    match entry {
        ClipboardEntry::Image { mime, bytes, .. } => {
            assert_eq!(mime, "image/png");
            assert!(!bytes.is_empty());
        }
        ClipboardEntry::Text(_) => panic!("expected image"),
    }

    let _ = std::fs::remove_file(path);
}

#[test]
fn image_entry_defers_thumbnail_decoding() {
    let img = RgbaImage::from_pixel(8, 4, Rgba([0, 255, 0, 255]));
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("test image encoding should work");

    let entry = super::image::clipboard_entry_from_image_bytes("image/png".to_string(), png)
        .expect("image entry should be created");

    match entry {
        ClipboardEntry::Image { thumbnail_png, .. } => assert!(thumbnail_png.is_none()),
        ClipboardEntry::Text(_) => panic!("expected image entry"),
    }
}

#[test]
fn builds_rgba_and_png_thumbnail_on_demand() {
    let img = RgbaImage::from_pixel(8, 4, Rgba([0, 255, 0, 255]));
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("test image encoding should work");

    let thumbnail = super::make_thumbnail("image/png", &png.into())
        .expect("valid image should produce a thumbnail");

    assert_eq!((thumbnail.width, thumbnail.height), (8, 4));
    assert_eq!(thumbnail.rgba.len(), 8 * 4 * 4);
    assert!(thumbnail.png.starts_with(&[137, 80, 78, 71]));
}

#[test]
fn preview_is_larger_than_thumbnail_but_remains_bounded() {
    let img = RgbaImage::from_pixel(2000, 1000, Rgba([30, 80, 150, 255]));
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .unwrap();
    assert_eq!(image_dimensions("image/png", &png), Some((2000, 1000)));
    let bytes = png.into();
    let thumbnail = make_thumbnail("image/png", &bytes).unwrap();
    let preview = make_preview("image/png", &bytes, || false).unwrap();
    assert_eq!((thumbnail.width, thumbnail.height), (400, 200));
    assert_eq!((preview.width, preview.height), (1600, 800));
    assert_eq!(preview.rgba.len(), 1600 * 800 * 4);
}

#[test]
fn original_dimensions_and_preview_support_jpeg_and_webp() {
    for (mime, format) in [
        ("image/jpeg", ImageFormat::Jpeg),
        ("image/webp", ImageFormat::WebP),
    ] {
        let image = DynamicImage::ImageRgb8(::image::RgbImage::from_pixel(
            240,
            480,
            ::image::Rgb([25, 75, 150]),
        ));
        let mut encoded = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut encoded), format)
            .unwrap();
        assert_eq!(image_dimensions(mime, &encoded), Some((240, 480)));
        let preview = make_preview(mime, &encoded.into(), || false).unwrap();
        assert_eq!((preview.width, preview.height), (240, 480));
    }
    assert!(image_dimensions("image/png", &[0, 1, 2]).is_none());
    assert!(make_preview("image/png", &vec![0, 1, 2].into(), || false).is_none());
}

#[test]
fn streamed_preview_obeys_cancellation_during_decode() {
    let png = encode_large_test_png().into();
    let calls = std::cell::Cell::new(0);
    let preview = make_preview("image/png", &png, || {
        calls.set(calls.get() + 1);
        calls.get() > 20
    });
    assert!(preview.is_none());
    assert_eq!(calls.get(), 21);
    assert!(make_preview("image/png", &png, || true).is_none());
}

fn encode_large_test_png() -> Vec<u8> {
    let img = RgbaImage::from_fn(1024, 768, |x, y| {
        let mixed = x
            .wrapping_mul(0x9e37_79b9)
            .wrapping_add(y.wrapping_mul(0x85eb_ca6b));
        Rgba([
            mixed as u8,
            mixed.rotate_left(11) as u8,
            mixed.rotate_left(21) as u8,
            255,
        ])
    });
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("test image encoding should work");
    png
}

#[test]
fn streams_large_png_directly_into_bounded_thumbnail_storage() {
    let png = encode_large_test_png();

    let thumbnail = super::make_thumbnail("image/png", &png.into())
        .expect("valid large PNG should produce a thumbnail");

    assert_eq!((thumbnail.width, thumbnail.height), (400, 300));
    assert_eq!(thumbnail.rgba.len(), 400 * 300 * 4);
}

#[test]
#[ignore = "manual benchmark for the 2-4 MiB clipboard-image workload"]
fn benchmark_large_png_thumbnail_decode() {
    let png = encode_large_test_png();
    assert!(
        (2 * 1024 * 1024..=4 * 1024 * 1024).contains(&png.len()),
        "benchmark PNG is {} bytes",
        png.len()
    );

    let started = std::time::Instant::now();
    let thumbnail = super::make_thumbnail("image/png", &png.into())
        .expect("benchmark PNG should produce a thumbnail");
    eprintln!(
        "decoded 2-4 MiB PNG into {}x{} thumbnail in {:?}",
        thumbnail.width,
        thumbnail.height,
        started.elapsed()
    );
}

#[test]
fn rejects_thumbnail_with_oversized_dimensions() {
    let huge = RgbaImage::from_pixel(9000, 1, Rgba([255, 0, 0, 255]));
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(huge)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("huge test image encoding should work");

    assert!(super::make_thumbnail("image/png", &png.into()).is_none());
}

#[test]
fn rejects_malformed_image_bytes_for_thumbnail() {
    assert!(super::make_thumbnail("image/png", &vec![1, 2, 3, 4, 5, 6, 7].into()).is_none());
}

fn wayland_tests_enabled() -> bool {
    std::env::var("CLIPPY_LAND_RUN_WAYLAND_TESTS")
        .map(|v| v == "1")
        .unwrap_or(false)
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("XDG_RUNTIME_DIR").is_some()
}

fn read_text_with_retry(expected: &str, retries: usize) -> bool {
    for _ in 0..retries {
        if read_clipboard_text().as_deref() == Some(expected) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

fn read_image_with_retry(retries: usize) -> Option<ClipboardEntry> {
    for _ in 0..retries {
        if let Some(entry) = read_clipboard_image() {
            return Some(entry);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

#[test]
#[ignore = "requires CLIPPY_LAND_RUN_WAYLAND_TESTS=1 and a live Wayland session"]
fn wayland_clipboard_text_round_trip() {
    if !wayland_tests_enabled() {
        return;
    }

    let text = "clippy-land-wayland-text";
    assert!(write_clipboard_text(text));
    assert!(read_text_with_retry(text, 20));
}

#[test]
#[ignore = "requires CLIPPY_LAND_RUN_WAYLAND_TESTS=1 and a live Wayland session"]
fn wayland_clipboard_image_round_trip() {
    if !wayland_tests_enabled() {
        return;
    }

    let img = RgbaImage::from_pixel(2, 2, Rgba([255, 0, 0, 255]));
    let mut png = Vec::new();
    DynamicImage::ImageRgba8(img)
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .expect("test image encoding should work");

    assert!(write_clipboard_image("image/png", &png));

    let read = read_image_with_retry(20).expect("clipboard image should be readable");
    match read {
        ClipboardEntry::Image { mime, bytes, .. } => {
            assert_eq!(mime, "image/png");
            assert_eq!(bytes, png);
        }
        ClipboardEntry::Text(_) => panic!("expected image entry"),
    }
}

fn encode(format: ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let image = DynamicImage::ImageRgb8(::image::RgbImage::from_pixel(
        width,
        height,
        ::image::Rgb([25, 75, 150]),
    ));
    let mut encoded = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut encoded), format)
        .expect("test image encoding should work");
    encoded
}

// These tests only read the process-wide limits: lowering them here would make
// the decoding tests that run in parallel fail spuriously.
#[test]
fn image_validity_follows_mime_and_default_dimension_limits() {
    let png = encode(ImageFormat::Png, 4, 4);
    let jpeg = encode(ImageFormat::Jpeg, 4, 4);
    let webp = encode(ImageFormat::WebP, 4, 4);
    let huge = encode(ImageFormat::Png, 9000, 1);

    assert!(super::image::is_valid_image_bytes("image/png", &png));
    assert!(super::image::is_valid_image_bytes("image/jpeg", &jpeg));
    assert!(super::image::is_valid_image_bytes("image/webp", &webp));
    assert!(!super::image::is_valid_image_bytes("image/png", &jpeg));
    assert!(!super::image::is_valid_image_bytes("image/jpeg", &png));
    assert!(!super::image::is_valid_image_bytes("image/webp", &[0; 16]));
    assert!(!super::image::is_valid_image_bytes("image/bmp", &png));
    assert!(!super::image::is_valid_image_bytes("image/png", &[]));
    assert!(
        !super::image::is_valid_image_bytes("image/png", &huge),
        "width above the default limit is rejected"
    );
}

#[test]
fn image_entry_rejects_empty_and_oversized_images() {
    assert!(clipboard_entry_from_image_bytes("image/png".to_string(), Vec::new()).is_none());
    assert!(
        clipboard_entry_from_image_bytes(
            "image/png".to_string(),
            encode(ImageFormat::Png, 9000, 1)
        )
        .is_none()
    );
}

#[test]
fn image_entry_hash_is_stable_and_depends_on_mime_and_bytes() {
    let png = encode(ImageFormat::Png, 4, 4);
    let first = clipboard_entry_from_image_bytes("image/png".to_string(), png.clone()).unwrap();
    let again = clipboard_entry_from_image_bytes("image/png".to_string(), png.clone()).unwrap();
    let other_mime =
        clipboard_entry_from_image_bytes("image/jpeg".to_string(), encode(ImageFormat::Jpeg, 4, 4))
            .unwrap();
    assert!(
        clipboard_entry_from_image_bytes("image/jpeg".to_string(), png.clone()).is_none(),
        "the bytes must match the declared mime type"
    );
    let other_bytes =
        clipboard_entry_from_image_bytes("image/png".to_string(), encode(ImageFormat::Png, 5, 5))
            .unwrap();

    let hash = |entry: &ClipboardEntry| match entry {
        ClipboardEntry::Image { hash, .. } => *hash,
        ClipboardEntry::Text(_) => panic!("expected image entry"),
    };
    assert_eq!(hash(&first), hash(&again));
    assert_ne!(hash(&first), hash(&other_mime));
    assert_ne!(hash(&first), hash(&other_bytes));
    assert_eq!(first, again);
}

#[test]
fn image_entry_respects_configured_byte_limit() {
    let png = encode(ImageFormat::Png, 4, 4);
    super::configure_limits(png.len() - 1, 8192);
    assert!(
        clipboard_entry_from_image_bytes("image/png".to_string(), png.clone()).is_none(),
        "entries larger than the configured limit are rejected"
    );
    assert!(clipboard_entry_from_image_bytes("image/png".to_string(), Vec::new()).is_none());
    super::configure_limits(
        super::DEFAULT_MAX_IMAGE_BYTES,
        super::DEFAULT_MAX_IMAGE_DIMENSION_PX,
    );
}

#[test]
fn image_entry_from_path_maps_extensions_and_ignores_unknown_or_missing_files() {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("time should be after unix epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("clippy-land-ext-{unique}"));
    std::fs::create_dir_all(&dir).unwrap();

    let mime_of = |path: &std::path::Path| {
        clipboard_entry_from_image_path(path).map(|entry| match entry {
            ClipboardEntry::Image { mime, .. } => mime,
            ClipboardEntry::Text(_) => panic!("expected image entry"),
        })
    };

    for (name, bytes, expected) in [
        (
            "photo.JPG",
            encode(ImageFormat::Jpeg, 2, 2),
            Some("image/jpeg"),
        ),
        (
            "photo.jpeg",
            encode(ImageFormat::Jpeg, 2, 2),
            Some("image/jpeg"),
        ),
        (
            "photo.WEBP",
            encode(ImageFormat::WebP, 2, 2),
            Some("image/webp"),
        ),
        ("notes.txt", b"not an image".to_vec(), None),
        ("noext", encode(ImageFormat::Png, 2, 2), None),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(mime_of(&path), expected.map(str::to_string), "{name}");
    }

    assert!(clipboard_entry_from_image_path(&dir.join("missing.png")).is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn uri_list_parsing_skips_comments_foreign_schemes_and_decodes_escapes() {
    let list = "# comment\n\nhttp://example.com/a.png\nfile:///tmp/a%2Fb%20c.png\nfile:///tmp/second.jpg\n";
    assert_eq!(
        parse_first_local_path_from_uri_list(list),
        Some(PathBuf::from("/tmp/a/b c.png"))
    );
    assert_eq!(
        parse_first_local_path_from_uri_list("file:///tmp/trailing%zz.png"),
        None,
        "a malformed escape makes the URI unusable"
    );
    // A trailing `%` without two following characters is copied verbatim.
    assert_eq!(
        parse_first_local_path_from_uri_list("file:///tmp/a%2"),
        Some(PathBuf::from("/tmp/a%2"))
    );
    assert_eq!(
        parse_first_local_path_from_uri_list("file:///tmp/100%.png"),
        None,
        "two characters after `%` must be hex digits"
    );
    assert_eq!(
        parse_first_local_path_from_uri_list("file://"),
        None,
        "a scheme without a path yields nothing"
    );
    assert_eq!(
        parse_first_local_path_from_uri_list("file:///tmp/a.png\r\nfile:///tmp/b.png"),
        Some(PathBuf::from("/tmp/a.png")),
        "CR terminates the URI"
    );
    assert_eq!(parse_first_local_path_from_uri_list(""), None);
    assert_eq!(parse_first_local_path_from_uri_list("# only\n"), None);
    assert_eq!(
        parse_first_local_path_from_uri_list("file:///tmp/%C3%A9.png"),
        Some(PathBuf::from("/tmp/é.png"))
    );
    assert_eq!(
        parse_first_local_path_from_uri_list("file:///tmp/%FF.png"),
        None
    );
}

#[test]
fn runtime_image_configuration_defaults_are_the_documented_ones() {
    assert!(capture_images());
    assert_eq!(max_image_bytes(), DEFAULT_MAX_IMAGE_BYTES);
    assert_eq!(max_image_dimension_px(), DEFAULT_MAX_IMAGE_DIMENSION_PX);
    assert_eq!(DEFAULT_MAX_IMAGE_BYTES, 8 * 1024 * 1024);
    assert_eq!(DEFAULT_MAX_IMAGE_DIMENSION_PX, 8192);
}

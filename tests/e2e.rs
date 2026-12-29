//! End-to-end checks of the applet against the live COSMIC session.
//!
//! The applet runs as a real Wayland client with an isolated bus name, config,
//! and pinned-history file, while the test talks to it over D-Bus: `Toggle`
//! opens the popup and the debug interface (enabled with
//! `CLIPPY_LAND_DEBUG_IPC=1`) feeds it the same messages real key presses
//! produce. Nothing is typed into other windows, and the config disables the
//! auto-paste into the previously focused application. The clipboard is the
//! oracle; its previous content is restored at the end.
//!
//! Run with `CLIPPY_LAND_RUN_E2E=1 cargo test --test e2e -- --nocapture`
//! (`just e2e`). Without the variable, or without a Wayland session, the tests
//! are skipped so that `cargo test` stays hermetic.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use wl_clipboard_rs::copy::{MimeSource, MimeType as CopyMimeType, Options as CopyOptions, Source};
use wl_clipboard_rs::paste::{self, ClipboardType, MimeType as PasteMimeType, Seat};
use zbus::blocking::{Connection, Proxy};

const BIN: &str = env!("CARGO_BIN_EXE_cosmic-applet-clippy-land");
const RUN_ENV: &str = "CLIPPY_LAND_RUN_E2E";
const TOGGLE_INTERFACE: &str = "io.github.k33wee.ClippyLand";
const DEBUG_INTERFACE: &str = "io.github.k33wee.ClippyLand.Debug";
const TOGGLE_PATH: &str = "/io/github/k33wee/ClippyLand";
const DEBUG_PATH: &str = "/io/github/k33wee/ClippyLand/Debug";
const CLIPBOARD_TIMEOUT: Duration = Duration::from_secs(5);
const STARTUP_TIMEOUT: Duration = Duration::from_secs(10);

const RED_PNG: &[u8] = include_bytes!("fixtures/red.png");
const BLUE_PNG: &[u8] = include_bytes!("fixtures/blue.png");

fn live_session_requested() -> bool {
    std::env::var_os(RUN_ENV).is_some_and(|value| value == "1")
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("XDG_RUNTIME_DIR").is_some()
}

fn skip(reason: &str) {
    eprintln!("skipped: {reason} (set {RUN_ENV}=1 inside a Wayland session to run)");
}

/// Bus name of the applet the test starts; tied to the test process.
fn bus_name() -> String {
    // D-Bus name elements may not start with a digit, hence the `P` prefix.
    format!("io.github.k33wee.ClippyLand.E2e.P{:x}", std::process::id())
}

/// An applet instance with its own bus name, config, and state directory.
struct Applet {
    child: Child,
    directory: PathBuf,
    toggle: Proxy<'static>,
    debug: Proxy<'static>,
}

impl Applet {
    /// A new applet with files of its own.
    fn start() -> Self {
        Self::start_in(None)
    }

    /// Starts the applet where `previous` left off, like the next session
    /// does: the same config and saved history, a new process.
    fn restart(previous: Self) -> Self {
        let directory = previous.directory.clone();
        drop(previous);

        let connection = Connection::session().expect("session bus should be reachable");
        let dbus = zbus::blocking::fdo::DBusProxy::new(&connection).expect("fdo proxy should bind");
        let bus_name = bus_name();
        let started = Instant::now();
        while dbus
            .name_has_owner(
                zbus::names::BusName::try_from(bus_name.as_str()).expect("valid bus name"),
            )
            .unwrap_or(true)
        {
            assert!(
                started.elapsed() < STARTUP_TIMEOUT,
                "the stopped applet still owns {bus_name}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }

        Self::start_in(Some(directory))
    }

    fn start_in(previous: Option<PathBuf>) -> Self {
        let directory = previous.unwrap_or_else(|| {
            let directory = std::env::temp_dir().join(format!(
                "clippy-land-e2e-{}-{}",
                std::process::id(),
                SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .expect("clock should be after unix epoch")
                    .as_nanos()
            ));
            std::fs::create_dir_all(&directory).expect("e2e directory should be creatable");
            directory
        });
        let config = directory.join("config.toml");
        if !config.exists() {
            std::fs::write(
                &config,
                "paste_on_action = false\nclose_popup_on_action = false\nmax_history = 30\nmax_pinned = 5\n",
            )
            .expect("e2e config should be writable");
        }
        let log_path = directory.join(format!(
            "applet-{}.log",
            std::fs::read_dir(&directory)
                .map(|entries| entries.count())
                .unwrap_or(0)
        ));
        let log = std::fs::File::create(&log_path).expect("applet log should be creatable");
        let log_for_errors = log.try_clone().expect("applet log should be clonable");

        let bus_name = bus_name();
        let child = Command::new(BIN)
            .arg("--no-standalone")
            .env("CLIPPY_LAND_BUS_NAME", &bus_name)
            .env("CLIPPY_LAND_DEBUG_IPC", "1")
            .env("CLIPPY_LAND_DEBUG_CLIPBOARD", "1")
            .env("RUST_BACKTRACE", "1")
            .env("CLIPPY_LAND_DEBUG_VIEW", "1")
            .env("CLIPPY_LAND_CONFIG", &config)
            .env(
                "CLIPPY_LAND_PINNED_HISTORY",
                directory.join("pinned-history.toml"),
            )
            .env_remove("WAYLAND_SOCKET")
            .env_remove("X_PRIVILEGED_WAYLAND_SOCKET")
            .env_remove("COSMIC_PANEL_NAME")
            .stdin(Stdio::null())
            .stdout(Stdio::from(log))
            .stderr(Stdio::from(log_for_errors))
            .spawn()
            .expect("applet binary should start");

        let connection = Connection::session().expect("session bus should be reachable");
        let mut applet = Self {
            toggle: proxy(
                &connection,
                bus_name.as_str(),
                TOGGLE_PATH,
                TOGGLE_INTERFACE,
            ),
            debug: proxy(&connection, bus_name.as_str(), DEBUG_PATH, DEBUG_INTERFACE),
            child,
            directory,
        };

        // From here on `Drop` stops the applet, also when the name never shows up.
        let dbus = zbus::blocking::fdo::DBusProxy::new(&connection).expect("fdo proxy should bind");
        let started = Instant::now();
        loop {
            let owned = dbus
                .name_has_owner(
                    zbus::names::BusName::try_from(bus_name.as_str()).expect("valid bus name"),
                )
                .expect("name owner lookup should succeed");
            if owned {
                break;
            }
            if applet.child.try_wait().ok().flatten().is_some() {
                panic!(
                    "applet exited before owning its bus name; log: {}",
                    applet.log()
                );
            }
            assert!(
                started.elapsed() < STARTUP_TIMEOUT,
                "applet did not own {bus_name} within {STARTUP_TIMEOUT:?}; log: {}",
                applet.log()
            );
            std::thread::sleep(Duration::from_millis(50));
        }
        applet
    }

    fn toggle(&self) {
        eprintln!("toggle");
        self.toggle
            .call_method("Toggle", &())
            .expect("Toggle should be delivered");
    }

    /// Model summary from the debug interface; newest history entry first.
    /// A dropped connection means the applet died: fail with its log.
    fn history(&self) -> String {
        let reply = self
            .debug
            .call_method("History", &())
            .unwrap_or_else(|err| {
                panic!(
                    "History should be answered ({err}); applet log:\n{}",
                    self.log()
                )
            });
        reply
            .body()
            .deserialize::<String>()
            .expect("History should return a string")
    }

    fn key(&self, key: &str) {
        eprintln!("key {key}");
        self.debug
            .call_method("Key", &(key,))
            .expect("debug key should be delivered");
    }

    fn search(&self, query: &str) {
        self.debug
            .call_method("Search", &(query,))
            .expect("debug search should be delivered");
    }

    /// What the applet instances wrote to stderr, oldest first.
    fn log(&self) -> String {
        let mut logs: Vec<_> = std::fs::read_dir(&self.directory)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .map(|entry| (entry.file_name(), read_log(&entry.path())))
                    .filter(|(name, _)| name.to_string_lossy().starts_with("applet-"))
                    .collect()
            })
            .unwrap_or_default();
        logs.sort_by(|a, b| a.0.cmp(&b.0));
        logs.into_iter()
            .map(|(_, log)| log)
            .collect::<Vec<_>>()
            .join("\n")
    }
}

impl Drop for Applet {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        // The directory with the applet log is kept: tests print its path.
    }
}

fn proxy(
    connection: &Connection,
    bus_name: &str,
    path: &'static str,
    interface: &'static str,
) -> Proxy<'static> {
    Proxy::new(connection, bus_name.to_string(), path, interface).expect("D-Bus proxy should bind")
}

fn read_log(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// Polls `condition` for up to [`CLIPBOARD_TIMEOUT`]; a timeout fails the test
/// with the applet's view of its own state and its log.
fn wait_for(applet: &Applet, label: &str, mut condition: impl FnMut() -> bool) {
    let started = Instant::now();
    while !condition() {
        assert!(
            started.elapsed() < CLIPBOARD_TIMEOUT,
            "{label} did not happen within {CLIPBOARD_TIMEOUT:?}; clipboard offers {:?}, text {:?}; applet state:\n{}applet log:\n{}",
            offered_mimes(),
            paste_text(),
            applet.history(),
            applet.log()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Waits until the applet reports a history line starting with `prefix`.
fn wait_for_history_line(applet: &Applet, prefix: &str) {
    wait_for(applet, &format!("history to contain {prefix:?}"), || {
        applet
            .history()
            .lines()
            .any(|line| line.starts_with(prefix))
    });
}

fn wait_for_popup_open(applet: &Applet) {
    wait_for(applet, "popup to open", || {
        applet.history().contains("popup open")
    });
}

fn wait_for_hover(applet: &Applet, index: usize) {
    wait_for(applet, "hover to move", || {
        applet
            .history()
            .lines()
            .any(|line| line == format!("hover {index}"))
    });
}

fn copy_text(text: &str) {
    CopyOptions::new()
        .copy(
            Source::Bytes(text.as_bytes().to_vec().into()),
            CopyMimeType::Autodetect,
        )
        .expect("clipboard text should be copied");
}

fn copy_image_png(bytes: &[u8]) {
    CopyOptions::new()
        .copy(
            Source::Bytes(bytes.to_vec().into()),
            CopyMimeType::Specific("image/png".to_string()),
        )
        .expect("clipboard image should be copied");
}

fn paste(mime: &str) -> Option<Vec<u8>> {
    let Ok((mut pipe, _)) = paste::get_contents(
        ClipboardType::Regular,
        Seat::Unspecified,
        PasteMimeType::Specific(mime),
    ) else {
        return None;
    };
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn offered_mimes() -> Vec<String> {
    paste::get_mime_types_ordered(ClipboardType::Regular, Seat::Unspecified).unwrap_or_default()
}

fn paste_text() -> Option<String> {
    let Ok((mut pipe, _)) = paste::get_contents(
        ClipboardType::Regular,
        Seat::Unspecified,
        PasteMimeType::Text,
    ) else {
        return None;
    };
    let mut bytes = Vec::new();
    pipe.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8(bytes).ok()?;
    Some(text.trim_end_matches(['\n', '\r']).to_string())
}

/// The user's clipboard content, put back when the test ends (also on panic).
///
/// A selection lives only as long as the process that owns it, so the restore
/// goes through `wl-copy` (which stays around) when it is installed; without
/// it the content is served in-process and disappears with the test binary.
struct ClipboardBackup {
    first: Option<MimeSource>,
}

impl Drop for ClipboardBackup {
    fn drop(&mut self) {
        let Some(source) = self.first.take() else {
            return;
        };
        let (bytes, mime) = match source {
            MimeSource {
                source: Source::Bytes(bytes),
                mime_type: CopyMimeType::Specific(mime),
            } => (bytes, mime),
            _ => return,
        };
        // The daemonized `wl-copy` must not inherit our stdio: it would keep
        // any pipe the test runner reads open forever.
        let restored = Command::new("wl-copy")
            .args(["-n", "-t", &mime])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .ok()
            .and_then(|mut child| {
                child
                    .stdin
                    .take()
                    .expect("piped stdin")
                    .write_all(&bytes)
                    .ok()?;
                child.wait().ok().filter(|status| status.success())
            })
            .is_some();
        if !restored {
            let _ = CopyOptions::new().copy(Source::Bytes(bytes), CopyMimeType::Specific(mime));
        }
    }
}

impl ClipboardBackup {
    fn take() -> Self {
        let mimes = paste::get_mime_types_ordered(ClipboardType::Regular, Seat::Unspecified)
            .unwrap_or_default();
        let first = mimes
            .into_iter()
            .filter(|mime| {
                mime.starts_with("text/")
                    || matches!(mime.as_str(), "image/png" | "image/jpeg" | "image/webp")
            })
            .find_map(|mime| {
                let bytes = paste(&mime)?;
                Some(MimeSource {
                    source: Source::Bytes(bytes.into_boxed_slice()),
                    mime_type: CopyMimeType::Specific(mime),
                })
            });
        Self { first }
    }
}

/// Copies `text` and returns once the applet has recorded it in its history.
fn copy_text_and_wait(applet: &Applet, text: &str) {
    copy_text(text);
    wait_for_history_line(applet, &format!("text 0 {text}"));
}

/// Copies `png` and returns once the applet has recorded it in its history.
fn copy_png_and_wait(applet: &Applet, png: &[u8]) {
    copy_image_png(png);
    wait_for_history_line(applet, &format!("image 0 image/png {}", png.len()));
}

/// Every scenario runs in one test: they share one clipboard and one
/// compositor, so they must not run in parallel.
#[test]
fn clipboard_flows_via_toggle_popup() {
    if !live_session_requested() {
        return skip("no live session requested");
    }
    // Restored on exit, even when a scenario panics.
    let _clipboard = ClipboardBackup::take();
    let applet = Applet::start();
    eprintln!("applet logs: {}", applet.directory.display());

    text_history_recopy_via_toggle_popup(&applet);
    image_history_recopy_via_toggle_popup(&applet);
    search_filters_the_history_before_activation(&applet);
    private_mode_pauses_recording_until_switched_off(&applet);
    let applet = history_is_saved_and_restored_on_restart(applet);

    std::fs::remove_dir_all(&applet.directory).ok();
}

/// Waits until the history on disk lists `text` and an image blob exists.
fn wait_for_saved_history(applet: &Applet, text: &str) -> PathBuf {
    let manifest = applet.directory.join("pinned-history.toml");
    wait_for(applet, "the history to be saved", || {
        std::fs::read_to_string(&manifest).is_ok_and(|raw| raw.contains(text))
            && std::fs::read_dir(applet.directory.join("pinned-history.blobs"))
                .is_ok_and(|mut blobs| blobs.next().is_some())
    });
    manifest
}

fn history_is_saved_and_restored_on_restart(applet: Applet) -> Applet {
    eprintln!("scenario: history is saved and restored on restart");
    let first = &applet;
    copy_text_and_wait(first, "e2e-kept-across-restart");
    copy_png_and_wait(first, RED_PNG);
    let manifest = wait_for_saved_history(first, "e2e-kept-across-restart");

    let raw = std::fs::read_to_string(&manifest).expect("saved history should be readable");
    assert!(raw.contains("schema_version = 2"), "{raw}");
    assert!(
        raw.contains("e2e-after-private"),
        "earlier clips are saved too:\n{raw}"
    );
    assert!(!raw.contains("e2e-private-secret"), "{raw}");

    let applet = Applet::restart(applet);
    wait_for(&applet, "the saved history to be restored", || {
        applet
            .history()
            .lines()
            .any(|line| line.starts_with("image 0 image/png "))
            && applet.history().contains("text 0 e2e-kept-across-restart")
    });
    assert!(!applet.history().contains("e2e-private-secret"));

    applet
}

/// Time a clip gets to show up in the history before its absence counts.
const RECORDING_GRACE: Duration = Duration::from_millis(800);

fn private_mode_pauses_recording_until_switched_off(applet: &Applet) {
    eprintln!("scenario: private mode pauses recording until switched off");
    copy_text_and_wait(applet, "e2e-before-private");

    applet.toggle();
    wait_for_popup_open(applet);
    applet.key("private");
    wait_for(applet, "private mode to be reported", || {
        applet.history().contains("private on")
    });

    copy_text("e2e-private-secret");
    std::thread::sleep(RECORDING_GRACE);
    assert!(
        !applet.history().contains("e2e-private-secret"),
        "a clip copied in private mode must not be recorded:\n{}",
        applet.history()
    );
    assert!(
        applet.history().contains("e2e-before-private"),
        "private mode keeps the existing history:\n{}",
        applet.history()
    );

    // The secret is still the current selection: leaving private mode must
    // not record it; only the next copy is.
    applet.key("private");
    wait_for(applet, "private mode to be reported off", || {
        applet.history().contains("private off")
    });
    assert!(!applet.history().contains("e2e-private-secret"));
    copy_text_and_wait(applet, "e2e-after-private");
    assert!(!applet.history().contains("e2e-private-secret"));

    applet.key("escape");
    wait_for(applet, "popup to close", || {
        applet.history().contains("popup closed")
    });
}

fn text_history_recopy_via_toggle_popup(applet: &Applet) {
    eprintln!("scenario: text history recopy via toggle popup");
    copy_text_and_wait(applet, "e2e-text-first");
    copy_text_and_wait(applet, "e2e-text-second");

    applet.toggle();
    wait_for_popup_open(applet);
    applet.key("down");
    wait_for_hover(applet, 0);
    applet.key("enter");

    wait_for(applet, "the activated row to be copied back", || {
        paste_text().as_deref() == Some("e2e-text-second")
    });

    applet.key("escape");
    wait_for(applet, "popup to close", || {
        applet.history().contains("popup closed")
    });
}

fn image_history_recopy_via_toggle_popup(applet: &Applet) {
    eprintln!("scenario: image history recopy via toggle popup");
    copy_png_and_wait(applet, RED_PNG);
    copy_png_and_wait(applet, BLUE_PNG);

    applet.toggle();
    wait_for_popup_open(applet);
    applet.key("down");
    wait_for_hover(applet, 0);
    applet.key("enter");

    wait_for(applet, "the activated image row to be copied back", || {
        paste("image/png").as_deref() == Some(BLUE_PNG)
    });

    applet.key("escape");
    wait_for(applet, "popup to close", || {
        applet.history().contains("popup closed")
    });
}

fn search_filters_the_history_before_activation(applet: &Applet) {
    eprintln!("scenario: search filters the history before activation");
    copy_text_and_wait(applet, "e2e-search-alpha");
    copy_text_and_wait(applet, "e2e-search-beta");
    copy_text_and_wait(applet, "e2e-other");

    applet.toggle();
    wait_for_popup_open(applet);
    applet.search("search-beta");
    wait_for(applet, "search query to be applied", || {
        applet.history().contains("search search-beta")
    });
    applet.key("down");
    // Only the matching row is listed, so it is the first one keyboard
    // navigation lands on even though it is not the newest entry.
    wait_for_hover(applet, 1);
    applet.key("enter");

    wait_for(applet, "the filtered row to be copied back", || {
        paste_text().as_deref() == Some("e2e-search-beta")
    });

    applet.key("escape");
    wait_for(applet, "popup to close", || {
        applet.history().contains("popup closed")
    });
}

//! Event-driven D-Bus IPC for the external `--toggle` command.
//!
//! The running applet owns a well-known name on the user's session bus. A short-lived
//! `--toggle` process calls its `Toggle` method, so the applet sleeps until a request arrives
//! instead of polling a signal file while idle.

use std::hash::{Hash, Hasher};
use std::time::SystemTime;

use crate::app::Message;
use cosmic::iced::Subscription;
use cosmic::iced::futures::SinkExt;
use cosmic::iced::futures::channel::mpsc;
use cosmic::iced::stream::channel;

/// Well-known bus name owned by the running applet.
pub(crate) const BUS_NAME: &str = "io.github.k33wee.ClippyLand";
/// Object path that serves [`INTERFACE_NAME`].
pub(crate) const OBJECT_PATH: &str = "/io/github/k33wee/ClippyLand";
/// D-Bus interface exposing the `Toggle` method.
pub(crate) const INTERFACE_NAME: &str = "io.github.k33wee.ClippyLand";
const BUS_NAME_ENV: &str = "CLIPPY_LAND_BUS_NAME";

/// Ask the running applet to toggle its popup over the user's session bus.
///
/// # Errors
///
/// Returns an error when the session bus is unreachable or no applet owns the
/// bus name.
pub fn send_toggle() -> std::io::Result<()> {
    let started_ms = unix_timestamp_ms().ok();
    let bus_name = bus_name();
    let connection = zbus::blocking::Connection::session().map_err(dbus_io_error)?;
    let proxy = zbus::blocking::Proxy::new(&connection, bus_name, OBJECT_PATH, INTERFACE_NAME)
        .map_err(dbus_io_error)?;
    proxy.call_method("Toggle", &()).map_err(dbus_io_error)?;

    if let (Some(started_ms), Ok(completed_ms)) = (started_ms, unix_timestamp_ms()) {
        ipc_timing_log(format!(
            "ipc D-Bus toggle completed in {}ms",
            completed_ms.saturating_sub(started_ms)
        ));
    }
    Ok(())
}

#[derive(Clone)]
struct ToggleService {
    output: mpsc::Sender<Message>,
}

#[zbus::interface(name = "io.github.k33wee.ClippyLand")]
impl ToggleService {
    async fn toggle(&self) {
        let mut output = self.output.clone();
        match output.send(Message::ToggleViaIpc).await {
            Ok(()) => ipc_timing_log("ipc D-Bus toggle delivered to applet"),
            Err(_) => ipc_timing_log("ipc D-Bus toggle receiver closed before delivery"),
        }
    }
}

struct DbusToggleWatcher;

impl Hash for DbusToggleWatcher {
    fn hash<H: Hasher>(&self, state: &mut H) {
        "clippy-land-dbus-toggle-watcher".hash(state);
    }
}

/// Listen for toggle requests without periodic wakeups while the applet is idle.
pub fn toggle_watcher() -> Subscription<Message> {
    Subscription::run_with(DbusToggleWatcher, |_| {
        channel(1, |output: mpsc::Sender<Message>| async move {
            let connection = zbus::connection::Builder::session()
                .and_then(|builder| builder.name(bus_name()))
                .and_then(|builder| builder.serve_at(OBJECT_PATH, ToggleService { output }));

            match connection {
                Ok(builder) => match builder.build().await {
                    Ok(_connection) => {
                        ipc_timing_log("ipc D-Bus toggle service ready");
                        futures_util::future::pending::<()>().await;
                    }
                    Err(err) => {
                        crate::log_line!("Failed to start clippy-land D-Bus service: {err}");
                        // Keep this subscription alive. Ending it would make iced repeatedly
                        // recreate a failing subscription and waste CPU.
                        futures_util::future::pending::<()>().await;
                    }
                },
                Err(err) => {
                    crate::log_line!("Failed to configure clippy-land D-Bus service: {err}");
                    futures_util::future::pending::<()>().await;
                }
            }
        })
    })
}

/// Bus name to use: `CLIPPY_LAND_BUS_NAME` when set and non-empty, else
/// [`BUS_NAME`]; the override keeps tests and the e2e run away from the user's
/// real applet.
#[must_use]
fn bus_name() -> String {
    std::env::var(BUS_NAME_ENV)
        .ok()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| BUS_NAME.to_owned())
}

fn dbus_io_error(error: zbus::Error) -> std::io::Error {
    std::io::Error::other(error)
}

fn unix_timestamp_ms() -> std::io::Result<u128> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .map_err(std::io::Error::other)
}

fn ipc_timing_log(message: impl std::fmt::Display) {
    if std::env::var_os("CLIPPY_LAND_DEBUG_TIMING").is_some() {
        crate::log_line!("[clippy-land timing] {message}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Only these tests touch `CLIPPY_LAND_BUS_NAME`; every other reader goes
    // through `bus_name()` at process start, outside the test harness.
    fn with_bus_name_env<R>(value: Option<&str>, test: impl FnOnce() -> R) -> R {
        use std::sync::Mutex;
        static LOCK: Mutex<()> = Mutex::new(());
        let _guard = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        // SAFETY: the environment lock above serializes the only writers, and
        // no other thread reads this variable while the guard is held.
        unsafe {
            match value {
                Some(value) => std::env::set_var(BUS_NAME_ENV, value),
                None => std::env::remove_var(BUS_NAME_ENV),
            }
        }
        let result = test();
        unsafe { std::env::remove_var(BUS_NAME_ENV) };
        result
    }

    #[test]
    fn well_known_names_are_valid_and_distinct() {
        assert!(zbus::names::WellKnownName::try_from(BUS_NAME).is_ok());
        assert_eq!(BUS_NAME, INTERFACE_NAME);
        assert_ne!(BUS_NAME, OBJECT_PATH);
        assert!(OBJECT_PATH.starts_with('/'));
    }

    #[test]
    fn bus_name_defaults_to_the_well_known_name() {
        with_bus_name_env(None, || assert_eq!(bus_name(), BUS_NAME));
    }

    #[test]
    fn bus_name_honors_a_non_empty_override_and_ignores_blank_values() {
        with_bus_name_env(Some("io.github.k33wee.ClippyLand.Test"), || {
            assert_eq!(bus_name(), "io.github.k33wee.ClippyLand.Test");
        });
        with_bus_name_env(Some(""), || assert_eq!(bus_name(), BUS_NAME));
    }

    #[test]
    fn unix_timestamp_ms_is_after_the_epoch() {
        let now = unix_timestamp_ms().expect("system clock is after the unix epoch");
        assert!(now > 1_600_000_000_000);
        assert!(
            unix_timestamp_ms().unwrap() >= now,
            "monotonic enough for durations"
        );
    }

    #[test]
    fn zbus_errors_map_to_io_errors_without_panic() {
        let err = dbus_io_error(zbus::Error::Address("unix:path=/nonexistent".into()));
        assert_eq!(err.kind(), std::io::ErrorKind::Other);
    }

    #[tokio::test]
    async fn toggle_service_delivers_the_ipc_message_and_survives_a_closed_receiver() {
        let (output, mut input) = mpsc::channel(4);
        let service = ToggleService { output };

        service.toggle().await;
        assert!(matches!(input.try_recv(), Ok(Message::ToggleViaIpc)));

        input.close();
        service.toggle().await; // receiver closed: must not panic
    }
}

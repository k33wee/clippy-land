//! Logging that survives the panel going away, and process-wide shutdown
//! handling when the compositor connection is lost.
//!
//! COSMIC Panel pipes an applet's stderr. At logout the panel can exit before
//! its applets, leaving that pipe broken: every [`eprintln!`] after that moment
//! panics with `failed printing to stderr: Broken pipe`, because `eprintln!`
//! treats a failed write as a panic. Threads that panic while holding the
//! shared Wayland connection's lock poison it, so the other users of that
//! connection panic too, and a panic inside a `Drop` during unwinding turns the
//! whole thing into `abort()` (SIGABRT, #51).
//!
//! [`keep_stderr_writable`] removes the cause: the applet drains its own stderr
//! and forwards it to the panel, so nobody's `eprintln!` can fail. On top of
//! that, [`log_line!`] never panics, and [`connection_lost`] ends the process
//! as soon as a service observes that the compositor is gone: without a
//! compositor there is nothing left for the applet to do, and exiting first
//! skips the libcosmic/winit teardown entirely.

/// `eprintln!` that ignores write errors instead of panicking.
#[macro_export]
macro_rules! log_line {
    ($($arg:tt)*) => {{
        let _ = std::io::Write::write_fmt(&mut std::io::stderr().lock(), format_args!($($arg)*));
    }};
}

use std::mem::ManuallyDrop;
use std::sync::atomic::{AtomicBool, Ordering};

static SHUTTING_DOWN: AtomicBool = AtomicBool::new(false);

pub fn shutting_down() -> bool {
    SHUTTING_DOWN.load(Ordering::Acquire)
}

/// Whether a dispatch error means the compositor went away (EOF, broken pipe,
/// connection reset) rather than a protocol error caused by this client.
pub fn is_connection_lost(err: &wayland_client::DispatchError) -> bool {
    use wayland_client::backend::WaylandError;
    match err {
        wayland_client::DispatchError::Backend(WaylandError::Io(err)) => !matches!(
            err.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted
        ),
        wayland_client::DispatchError::Backend(_)
        | wayland_client::DispatchError::BadMessage { .. } => false,
    }
}

/// Called from any thread once a Wayland connection to the compositor has been
/// lost. Logs without panicking and exits the process with status 0: the
/// session is ending, so this is a normal exit rather than a failure.
pub fn connection_lost(service: &str, err: impl std::fmt::Display) -> ! {
    SHUTTING_DOWN.store(true, Ordering::Release);
    crate::log_line!("clippy-land: {service} lost the Wayland connection ({err}); exiting");
    std::process::exit(0);
}

/// Makes sure writing to stderr can never fail because the panel exited.
///
/// COSMIC Panel connects an applet's stderr to a pipe it reads. Dependencies
/// (`wayland-backend`, calloop, tracing-subscriber) report errors with
/// `eprintln!`, which panics on a failed write; `wayland-backend` does so while
/// holding the connection lock, which poisons it for every other thread. When
/// stderr is a pipe, replace it with a pipe this process drains in a small
/// relay thread that forwards to the original pipe and ignores write errors.
pub fn keep_stderr_writable() {
    use std::io::Read;
    use std::os::fd::{FromRawFd, OwnedFd};

    let is_fifo = rustix::fs::fstat(std::io::stderr())
        .map(|stat| rustix::fs::FileType::from_raw_mode(stat.st_mode).is_fifo())
        .unwrap_or(false);
    if !is_fifo {
        // Terminal or a file (debug launcher): writes do not break.
        return;
    }

    let (mut reader, writer) = match os_pipe::pipe() {
        Ok(pair) => pair,
        Err(err) => {
            log_line!("clippy-land: cannot shield stderr ({err})");
            return;
        }
    };
    // SAFETY: this runs on the main thread before any other thread exists, so
    // nobody else can observe descriptor 2 changing underneath them.
    unsafe {
        let original = match rustix::io::dup(std::io::stderr()) {
            Ok(fd) => fd,
            Err(err) => {
                log_line!("clippy-land: cannot shield stderr ({err})");
                return;
            }
        };
        let _ = rustix::io::fcntl_setfd(&original, rustix::io::FdFlags::CLOEXEC);
        // Temporarily own descriptor 2 so `dup2` can replace it; the handle is
        // leaked afterwards so the new stderr stays open.
        let mut stderr = ManuallyDrop::new(OwnedFd::from_raw_fd(2));
        if let Err(err) = rustix::io::dup2(&writer, &mut stderr) {
            log_line!("clippy-land: cannot shield stderr ({err})");
            return;
        }
        drop(writer); // fd 2 is now the relay's only writer

        let spawn = std::thread::Builder::new()
            .name("stderr-relay".into())
            .spawn(move || {
                let mut buffer = [0u8; 8192];
                loop {
                    let read = match reader.read(&mut buffer) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    // Keep draining even after the panel is gone: failing to
                    // forward is fine, a writer panicking is not.
                    let mut forwarded = 0;
                    while forwarded < read {
                        match rustix::io::write(&original, &buffer[forwarded..read]) {
                            Ok(0) | Err(_) => break,
                            Ok(n) => forwarded += n,
                        }
                    }
                }
            });
        if let Err(err) = spawn {
            log_line!("clippy-land: cannot shield stderr ({err})");
        }
    }
}

/// Exits quietly instead of unwinding if a panic happens while the compositor
/// is gone. Upstream code (libcosmic, winit, calloop) logs through
/// `eprintln!`, which panics once the panel's stderr pipe is closed; after
/// that, panicking during teardown risks a nested panic and `abort()`.
///
/// [`keep_stderr_writable`] already makes that pipe unbreakable; this is the
/// safety net for a lost race (the relay thread not having started, or a
/// panic from another source during teardown).
pub fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if shutting_down() {
            std::process::exit(0);
        }
        default_hook(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_io_errors_mean_the_compositor_is_gone() {
        use wayland_backend::client::WaylandError;
        use wayland_backend::protocol::ProtocolError;
        use wayland_client::DispatchError;
        let io = |kind| DispatchError::Backend(WaylandError::Io(std::io::Error::from(kind)));
        assert!(is_connection_lost(&io(std::io::ErrorKind::BrokenPipe)));
        assert!(is_connection_lost(&io(std::io::ErrorKind::UnexpectedEof)));
        assert!(is_connection_lost(&io(std::io::ErrorKind::ConnectionReset)));
        assert!(!is_connection_lost(&io(std::io::ErrorKind::WouldBlock)));
        assert!(!is_connection_lost(&io(std::io::ErrorKind::Interrupted)));
        assert!(!is_connection_lost(&DispatchError::Backend(
            WaylandError::Protocol(ProtocolError {
                code: 0,
                object_id: 1,
                object_interface: "wl_display".into(),
                message: "nope".into(),
            })
        )));
    }

    // Same setup, but the child shields stderr first: plain `eprintln!` (as used
    // by wayland-backend and friends) must then survive the broken pipe.
    #[test]
    fn shielded_stderr_keeps_eprintln_from_panicking() {
        const CHILD: &str = "shielded_child_with_broken_stderr";
        if std::env::var_os("CLIPPY_LAND_TEST_BROKEN_STDERR").is_none() {
            let (reader, writer) = os_pipe::pipe().unwrap();
            let mut child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", CHILD, "--nocapture"])
                .env("CLIPPY_LAND_TEST_BROKEN_STDERR", "1")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::from(writer))
                .spawn()
                .unwrap();
            drop(reader); // the panel is gone
            let status = child.wait().unwrap();
            assert!(status.success(), "child failed: {status}");
            return;
        }
        keep_stderr_writable();
        for _ in 0..20_000 {
            // More than the relay pipe's capacity, so the relay must keep draining.
            eprintln!("a very loud wayland backend");
        }
    }

    // Runs in a child process whose stderr is a pipe without a reader, like an
    // applet whose panel has already exited. `eprintln!` would panic here.
    #[test]
    fn log_line_survives_a_broken_stderr() {
        const CHILD: &str = "log_line_child_with_broken_stderr";
        if std::env::var_os("CLIPPY_LAND_TEST_BROKEN_STDERR").is_none() {
            let (reader, writer) = os_pipe::pipe().unwrap();
            let stderr = std::process::Stdio::from(writer);
            let mut child = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", CHILD, "--nocapture"])
                .env("CLIPPY_LAND_TEST_BROKEN_STDERR", "1")
                .stdout(std::process::Stdio::null())
                .stderr(stderr)
                .spawn()
                .unwrap();
            // The panel goes away: nobody reads the applet's stderr anymore.
            drop(reader);
            let status = child.wait().unwrap();
            assert!(status.success(), "child failed: {status}");
            return;
        }
        crate::log_line!("stderr is gone, this must not panic");
        let _ = std::io::Write::write_all(&mut std::io::stderr().lock(), b"still fine\n");
    }
}

#[cfg(test)]
mod exit_tests {
    use super::*;

    #[test]
    fn connection_lost_exits_with_success_in_the_reporting_thread() {
        const CHILD: &str = "connection_lost_child";
        if std::env::var_os("CLIPPY_LAND_TEST_CONNECTION_LOST").is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", CHILD, "--nocapture"])
                .env("CLIPPY_LAND_TEST_CONNECTION_LOST", "1")
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            assert_eq!(status.code(), Some(0), "the applet must exit cleanly");
            return;
        }

        std::thread::Builder::new()
            .name("service".into())
            .spawn(|| connection_lost("test service", "Broken pipe (os error 32)"))
            .unwrap()
            .join()
            .unwrap();
        panic!("connection_lost must not return");
    }
}

//! Command-line contract of the applet binary: `--help` prints the usage and
//! exits successfully, and `--toggle` fails cleanly when no applet owns the
//! requested bus name.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_cosmic-applet-clippy-land");

fn isolated_command(args: &[&str]) -> Command {
    let mut command = Command::new(BIN);
    command.args(args);
    // Never reach the applet the user may be running on this session bus.
    command.env(
        "CLIPPY_LAND_BUS_NAME",
        "io.github.k33wee.ClippyLand.CliTest.Missing",
    );
    command
}

#[test]
fn help_prints_usage_and_exits_successfully() {
    for flag in ["-h", "--help"] {
        let output = isolated_command(&[flag])
            .output()
            .expect("applet binary should run");
        assert!(output.status.success(), "{flag}: {:?}", output.status);
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(
            stdout.contains("Clippy Land - Clipboard history applet for COSMIC"),
            "{stdout}"
        );
        for expected in [
            "USAGE:",
            "-t, --toggle",
            "--standalone",
            "--no-standalone",
            "-h, --help",
            "Super+V",
        ] {
            assert!(
                stdout.contains(expected),
                "{flag}: missing {expected:?} in\n{stdout}"
            );
        }
    }
}

#[test]
fn toggle_fails_cleanly_when_no_applet_owns_the_bus_name() {
    let output = isolated_command(&["--toggle"])
        .output()
        .expect("applet binary should run");

    assert_eq!(output.status.code(), Some(1), "{:?}", output.status);
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("Failed to toggle clippy-land"), "{stderr}");
}

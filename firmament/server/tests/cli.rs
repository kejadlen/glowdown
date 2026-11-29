#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects
    )
)]

use std::io::Write as _;
use std::net::UdpSocket;
use std::time::Duration;

use assert_cmd::Command;
use assert_cmd::cargo::cargo_bin_cmd;
use predicates::prelude::*;

const RAINBOW: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/effects/rainbow.fnl");

fn cmd() -> Command {
    cargo_bin_cmd!("firmament-server")
}

fn map(text: &str) -> tempfile::NamedTempFile {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(text.as_bytes()).unwrap();
    file
}

#[test]
fn shows_help_and_the_built_in_effects() {
    cmd().arg("--help").assert().success().stdout(predicate::str::contains("stream"));
    cmd().args(["stream", "--help"]).assert().success().stdout(predicate::str::contains("Fennel"));
    cmd().assert().success().stdout(predicate::str::contains("Usage"));
}

#[test]
fn prints_its_version_and_completions() {
    cmd()
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("firmament-server "));
    cmd()
        .args(["--completions", "zsh"])
        .assert()
        .success()
        .stdout(predicate::str::contains("#compdef"));
}

#[test]
fn names_an_effect_file_it_cant_find() {
    cmd()
        .args(["stream", "sparkle.fnl", "--map", "leds.csv", "--host", "127.0.0.1"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("can't find the effect file sparkle.fnl"));
}

#[test]
fn names_the_line_of_a_bad_map() {
    let map = map("index,x,y,z,views\n0,0,0,0,1\n1,0,zero,0,1\n");
    cmd()
        .args(["stream", RAINBOW, "--host", "127.0.0.1", "--map"])
        .arg(map.path())
        .assert()
        .failure()
        // miette wraps the message to the terminal's width, so check its parts.
        .stderr(
            predicate::str::contains("line 3:")
                .and(predicate::str::contains("expected whole numbers")),
        );
}

#[test]
fn streams_a_builtin_effect_to_the_host() {
    let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
    receiver.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let port = receiver.local_addr().unwrap().port().to_string();
    let map = map("index,x,y,z,views\n0,0,0,0,1\n1,0,1,0,1\n");

    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin!("firmament-server"))
        .args([
            "stream",
            "rainbow",
            "--host",
            "127.0.0.1",
            "--port",
            &port,
            "--brightness",
            "255",
            "--map",
        ])
        .arg(map.path())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut buffer = [0; 64];
    let received = receiver.recv(&mut buffer);
    child.kill().unwrap();
    child.wait().unwrap();

    // The first frame, at t=0: red at the bottom, cyan 1.5 bands up at the top.
    assert_eq!(buffer[10..received.unwrap()], [255, 0, 0, 0, 255, 255]);
}

#[test]
fn names_the_builtin_effects_when_it_cant_find_one() {
    cmd()
        .args(["stream", "sparkle", "--map", "leds.csv", "--host", "127.0.0.1"])
        .assert()
        .failure()
        .stderr(
            predicate::str::contains("sparkle is neither an effect file nor a built-in effect")
                .and(predicate::str::contains("rainbow")),
        );
}

#[test]
fn needs_somewhere_to_stream() {
    cmd()
        .args(["stream", RAINBOW, "--map", "leds.csv"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--host <HOST>"));
}

#[cfg(feature = "preview")]
#[test]
fn occludes_only_in_the_preview() {
    cmd()
        .args(["stream", RAINBOW, "--map", "leds.csv", "--host", "127.0.0.1", "--occlude"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--preview"));
}

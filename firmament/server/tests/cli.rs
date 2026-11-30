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

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

/// An MQTT broker on a port of its own, for as long as the tests run.
fn mqtt_broker() -> u16 {
    let port = free_port();
    let config = serde_json::json!({
        "id": 0,
        "router": {
            "max_connections": 10,
            "max_outgoing_packet_count": 200,
            "max_segment_size": 1_048_576,
            "max_segment_count": 10,
        },
        "v4": {"1": {
            "name": "v4",
            "listen": format!("127.0.0.1:{port}"),
            "next_connection_delay_ms": 1,
            "connections": {
                "connection_timeout_ms": 60000,
                "max_payload_size": 20480,
                "max_inflight_count": 100,
                "dynamic_filters": true,
            },
        }},
    });
    let mut broker = rumqttd::Broker::new(serde_json::from_value(config).unwrap());
    std::thread::spawn(move || broker.start().unwrap());
    port
}

#[test]
fn serve_takes_its_settings_from_the_environment_and_keeps_the_password_out_of_help() {
    cmd()
        .args(["serve", "--help"])
        .env("FIRMAMENT_MQTT_PASSWORD", "hunter2")
        .assert()
        .success()
        .stdout(
            predicate::str::contains("FIRMAMENT_MQTT_URL")
                .and(predicate::str::contains("FIRMAMENT_MQTT_PASSWORD"))
                .and(predicate::str::contains("hunter2").not()),
        );
}

#[test]
fn serve_rejects_an_id_home_assistant_cant_take() {
    cmd()
        .args([
            "serve", "--map", "leds.csv", "--host", "wled", "--mqtt", "mqtt://b", "--id", "my tree",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("use only letters, digits, _, and -"));
}

#[test]
fn serve_rejects_a_broker_url_that_isnt_mqtt() {
    let map = map("index,x,y,z,views\n0,0,0,0,1\n1,0,1,0,1\n");
    cmd()
        .args(["serve", "--host", "wled", "--mqtt", "http://broker", "--map"])
        .arg(map.path())
        .assert()
        .failure()
        .stderr(predicate::str::contains("can't use the MQTT broker URL http://broker"));
}

#[test]
fn serves_home_assistant_then_goes_offline_when_terminated() {
    use rumqttc::Client;
    use rumqttc::Event;
    use rumqttc::MqttOptions;
    use rumqttc::Packet;
    use rumqttc::QoS;

    let broker = mqtt_broker();
    let wled = UdpSocket::bind("127.0.0.1:0").unwrap();
    wled.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
    let map = map("index,x,y,z,views\n0,0,0,0,1\n1,0,1,0,1\n");

    let (watcher, mut connection) =
        Client::new(MqttOptions::new("watcher", "127.0.0.1", broker), 16);
    watcher.subscribe("tree/availability", QoS::AtLeastOnce).unwrap();
    let (seen, availability) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for event in connection.iter() {
            if let Ok(Event::Incoming(Packet::Publish(p))) = event {
                let _ = seen.send(String::from_utf8(p.payload.to_vec()).unwrap());
            }
        }
    });

    let mut child = std::process::Command::new(assert_cmd::cargo::cargo_bin!("firmament-server"))
        .args(["serve", "--host", "127.0.0.1", "--id", "tree", "--map"])
        .arg(map.path())
        .env("FIRMAMENT_MQTT_URL", format!("mqtt://127.0.0.1:{broker}"))
        .env("FIRMAMENT_WLED_PORT", wled.local_addr().unwrap().port().to_string())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let wait = Duration::from_secs(30);
    assert_eq!(availability.recv_timeout(wait).unwrap(), "online");

    let on = r#"{"state": "ON", "effect": "rainbow", "brightness": 255}"#;
    watcher.publish("tree/set", QoS::AtLeastOnce, false, on).unwrap();
    let mut buffer = [0; 64];
    let received = wled.recv(&mut buffer).unwrap();
    // The first frame, at t=0: red at the bottom, cyan 1.5 bands up at the top.
    assert_eq!(buffer[10..received], [255, 0, 0, 0, 255, 255]);

    let terminated = std::process::Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(terminated.success());
    assert!(child.wait().unwrap().success());
    assert_eq!(availability.recv_timeout(wait).unwrap(), "offline");
}

#[test]
fn rejects_a_sentry_dsn_it_cant_read() {
    cmd()
        .arg("--version")
        .env("SENTRY_DSN", "not a dsn")
        .assert()
        .failure()
        .stderr(predicate::str::contains("SENTRY_DSN isn't a Sentry DSN"));
}

#[test]
fn takes_an_empty_sentry_dsn_as_unset() {
    cmd().arg("--version").env("SENTRY_DSN", "").assert().success();
}

#[test]
fn tells_sentry_why_it_stopped() {
    use std::io::Read as _;

    let sentry = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = sentry.local_addr().unwrap().port();
    let (heard, reports) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for stream in sentry.incoming() {
            let mut stream = stream.unwrap();
            stream.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            while let Ok(n @ 1..) = stream.read(&mut buffer) {
                request.extend_from_slice(&buffer[..n]);
            }
            stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n").unwrap();
            let _ = heard.send(String::from_utf8(request).unwrap());
        }
    });

    cmd()
        .args(["serve", "--map", "missing-leds.csv", "--host", "wled", "--mqtt", "mqtt://b"])
        .env("SENTRY_DSN", format!("http://key@127.0.0.1:{port}/1"))
        .assert()
        .failure();
    let report = reports.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(report.contains("missing-leds.csv"), "{report}");
    assert!(report.contains("fatal"), "{report}");
}

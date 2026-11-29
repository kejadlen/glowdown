//! The MQTT side of the server: it connects to the broker, carries out what the bridge says, and
//! hands the stream its changes.

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::time::Duration;
use std::time::Instant;

use rumqttc::Client;
use rumqttc::Event;
use rumqttc::LastWill;
use rumqttc::MqttOptions;
use rumqttc::Packet;
use rumqttc::QoS;
use rumqttc::RecvTimeoutError;

use crate::bridge::Action;
use crate::bridge::Bridge;
use crate::error::Error;
use crate::outage::Failure;
use crate::outage::Outage;
use crate::outage::report;
use crate::stream::Control;

/// How long to wait for the broker before checking the time and whether to stop.
pub const POLL: Duration = Duration::from_millis(100);
/// How long to wait before trying the broker again.
pub const RETRY: Duration = Duration::from_secs(1);

/// Where the broker is, and who to log in as.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Broker {
    /// As in `mqtt://broker:1883`.
    pub url: String,
    pub username: Option<String>,
    pub password: Option<String>,
}

/// The connection settings for `bridge`'s device, with a last will that marks it offline.
pub fn options(broker: &Broker, bridge: &Bridge) -> Result<MqttOptions, Error> {
    let separator = if broker.url.contains('?') { '&' } else { '?' };
    let url = format!("{}{separator}client_id={}", broker.url, bridge.device().id);
    let mut options = MqttOptions::parse_url(url)
        .map_err(|source| Error::MqttUrl { url: broker.url.clone(), source })?;
    if let Some(username) = &broker.username {
        options.set_credentials(username, broker.password.as_deref().unwrap_or_default());
    }
    let availability = &bridge.topics().availability;
    options.set_last_will(LastWill::new(availability, "offline", QoS::AtLeastOnce, true));
    options.set_keep_alive(Duration::from_secs(30));
    Ok(options)
}

/// Talk to the broker until `stopping`, sending the stream its changes over `controls`, then
/// say the light's offline and disconnect.
pub fn run(
    options: MqttOptions,
    mut bridge: Bridge,
    controls: &mpsc::Sender<Control>,
    stopping: &AtomicBool,
) {
    let (host, port) = options.broker_address();
    let (client, mut connection) = Client::new(options, 64);
    let mut outage = Outage::default();
    while !stopping.load(Ordering::SeqCst) {
        let now = Instant::now();
        let mut actions = match connection.recv_timeout(POLL) {
            Ok(Ok(Event::Incoming(Packet::ConnAck(_)))) => {
                outage.worked();
                tracing::info!("connected to the MQTT broker at {host}:{port}");
                bridge.connected(now)
            }
            Ok(Ok(Event::Incoming(Packet::Publish(publish)))) => {
                bridge.received(&publish.topic, &publish.payload)
            }
            Ok(Ok(_)) | Err(RecvTimeoutError::Timeout) => Vec::new(),
            Ok(Err(e)) => {
                if let Some(failure) = outage.failed(now) {
                    report(
                        failure.severity(),
                        &unreachable(&format!("{host}:{port}"), failure, &e),
                    );
                }
                std::thread::sleep(RETRY);
                Vec::new()
            }
            // Only once every client is gone, and this holds one.
            Err(RecvTimeoutError::Disconnected) => break, // cov-excl-line
        };
        actions.extend(bridge.tick(now));
        for action in actions {
            carry_out(&client, controls, action);
        }
    }
    // Dropping the connection without disconnecting has the broker publish the last will,
    // which marks the light offline.
}

/// What to say when the broker at `address` can't be reached.
fn unreachable(address: &str, failure: Failure, error: &dyn std::fmt::Display) -> String {
    match failure {
        Failure::Began => {
            format!("can't reach the MQTT broker at {address}: {error}; retrying every second")
        }
        Failure::Lasted(down) => {
            let minutes = down.as_secs() / 60;
            format!(
                "can't reach the MQTT broker at {address} for {minutes} minutes; still retrying"
            )
        }
    }
}

fn carry_out(client: &Client, controls: &mpsc::Sender<Control>, action: Action) {
    let sent = match action {
        Action::Publish { topic, payload, retain } => {
            client.try_publish(topic, QoS::AtLeastOnce, retain, payload)
        }
        Action::Subscribe(topic) => client.try_subscribe(topic, QoS::AtLeastOnce),
        Action::Unsubscribe(topic) => client.try_unsubscribe(topic),
        Action::Control(control) => {
            // The stream is gone only once it's stopped, so there's no one left to tell.
            let _ = controls.send(control);
            Ok(())
        }
        Action::Warn(message) => {
            tracing::warn!("{message}");
            Ok(())
        }
    };
    if let Err(e) = sent {
        tracing::warn!("can't queue a message for the MQTT broker: {e}");
    }
}

#[cfg(test)]
mod tests {
    use std::net::TcpListener;
    use std::sync::Arc;
    use std::thread;

    use serde_json::json;

    use super::*;
    use crate::catalog::Effect;
    use crate::light::Device;

    fn free_port() -> u16 {
        TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
    }

    /// A broker on a port of its own, for as long as the tests run.
    fn broker() -> u16 {
        let port = free_port();
        let config = json!({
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
        thread::spawn(move || broker.start().unwrap());
        port
    }

    fn bridge() -> Bridge {
        let device =
            Device { id: "tree".to_owned(), name: "Tree".to_owned(), version: "v1".to_owned() };
        Bridge::new(device, "ha", None).unwrap()
    }

    /// Everything published under `tree/`, as (topic, payload).
    fn watch(port: u16) -> (Client, mpsc::Receiver<(String, String)>) {
        let (client, mut connection) =
            Client::new(MqttOptions::new("watcher", "127.0.0.1", port), 16);
        client.subscribe("tree/#", QoS::AtLeastOnce).unwrap();
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || {
            for event in connection.iter() {
                if let Ok(Event::Incoming(Packet::Publish(p))) = event {
                    let payload = String::from_utf8(p.payload.to_vec()).unwrap();
                    let _ = sender.send((p.topic, payload));
                }
            }
        });
        (client, receiver)
    }

    fn next_on(messages: &mpsc::Receiver<(String, String)>, topic: &str) -> String {
        loop {
            let (t, payload) = messages.recv_timeout(Duration::from_secs(10)).unwrap();
            if t == topic {
                return payload;
            }
        }
    }

    #[test]
    fn plays_what_home_assistant_says_and_goes_offline_when_stopped() {
        let port = broker();
        let (watcher, messages) = watch(port);
        let bridge = bridge();
        let broker = Broker {
            url: format!("mqtt://127.0.0.1:{port}"),
            username: Some("user".to_owned()),
            password: None,
        };
        let options = options(&broker, &bridge).unwrap();
        let (controls, played) = mpsc::channel();
        let stopping = Arc::new(AtomicBool::new(false));
        let running = {
            let stopping = Arc::clone(&stopping);
            thread::spawn(move || run(options, bridge, &controls, &stopping))
        };

        assert_eq!(next_on(&messages, "tree/availability"), "online");
        let state: serde_json::Value =
            serde_json::from_str(&next_on(&messages, "tree/state")).unwrap();
        assert_eq!(state["state"], "OFF");

        watcher.publish("tree/set", QoS::AtLeastOnce, false, "not json").unwrap();
        watcher
            .publish("tree/set", QoS::AtLeastOnce, false, r#"{"state": "ON", "effect": "sun"}"#)
            .unwrap();
        let control = played.recv_timeout(Duration::from_secs(10)).unwrap();
        assert_eq!(control, Control::Play(Effect::builtin("sun").unwrap()));
        // The bad command changes nothing, but its state still goes out.
        assert!(next_on(&messages, "tree/state").contains(r#""state":"OFF""#));
        assert!(next_on(&messages, "tree/state").contains(r#""state":"ON""#));

        stopping.store(true, Ordering::SeqCst);
        running.join().unwrap();
        assert_eq!(next_on(&messages, "tree/availability"), "offline");
    }

    #[test]
    fn says_when_it_cant_queue_a_message() {
        let (client, connection) = Client::new(MqttOptions::new("gone", "127.0.0.1", 1), 1);
        drop(connection);
        carry_out(&client, &mpsc::channel().0, Action::Subscribe("tree/set".to_owned()));
        let (controls, played) = mpsc::channel();
        carry_out(&client, &controls, Action::Control(Control::Dark));
        assert_eq!(played.try_recv(), Ok(Control::Dark));
    }

    #[test]
    fn keeps_trying_a_broker_that_isnt_there_until_stopped() {
        let broker = Broker {
            url: format!("mqtt://127.0.0.1:{}", free_port()),
            username: None,
            password: None,
        };
        let options = options(&broker, &bridge()).unwrap();
        let stopping = Arc::new(AtomicBool::new(false));
        let running = {
            let stopping = Arc::clone(&stopping);
            thread::spawn(move || run(options, bridge(), &mpsc::channel().0, &stopping))
        };
        thread::sleep(RETRY + POLL);
        stopping.store(true, Ordering::SeqCst);
        running.join().unwrap();
    }

    #[test]
    fn names_itself_after_the_device_and_wills_itself_offline() {
        let broker = Broker {
            url: "mqtt://broker:1884?keep_alive_secs=5".to_owned(),
            username: None,
            password: None,
        };
        let options = options(&broker, &bridge()).unwrap();
        assert_eq!(options.client_id(), "tree");
        assert_eq!(options.broker_address(), ("broker".to_owned(), 1884));
        let will = options.last_will().unwrap();
        assert_eq!(
            (will.topic.as_str(), &will.message[..], will.retain),
            ("tree/availability", &b"offline"[..], true)
        );
    }

    #[test]
    fn rejects_a_url_that_isnt_mqtt() {
        let broker = Broker { url: "http://broker".to_owned(), username: None, password: None };
        let error = options(&broker, &bridge()).unwrap_err();
        assert!(matches!(&error, Error::MqttUrl { url, .. } if url == "http://broker"), "{error}");
    }

    #[test]
    fn says_where_the_broker_is_and_how_long_its_been_gone() {
        assert_eq!(
            unreachable("b:1883", Failure::Began, &"refused"),
            "can't reach the MQTT broker at b:1883: refused; retrying every second"
        );
        assert_eq!(
            unreachable("b:1883", Failure::Lasted(Duration::from_secs(419)), &"refused"),
            "can't reach the MQTT broker at b:1883 for 6 minutes; still retrying"
        );
    }
}

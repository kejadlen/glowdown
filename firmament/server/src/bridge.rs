//! Between Home Assistant and the stream: what to publish, and what to play, from what comes in
//! over MQTT. It does no I/O, so the MQTT client only carries out what it says.

use std::time::Duration;
use std::time::Instant;

use camino::Utf8PathBuf;

use crate::catalog::Catalog;
use crate::error::Error;
use crate::light::Command;
use crate::light::Device;
use crate::light::Light;
use crate::light::Topics;
use crate::light::discovery;
use crate::stream::Control;
use crate::wled::causes;

/// How long to wait for the light's own retained state after connecting, before starting off.
pub const RESTORE_WAIT: Duration = Duration::from_secs(1);
/// How often to look for effects added to or removed from the folder.
pub const RESCAN: Duration = Duration::from_secs(5);

pub struct Bridge {
    device: Device,
    topics: Topics,
    dir: Option<Utf8PathBuf>,
    catalog: Catalog,
    light: Light,
    restore: Restore,
    next_scan: Option<Instant>,
    scan_failing: bool,
}

enum Restore {
    /// Not connected yet.
    Pending,
    /// Subscribed to the light's state, to pick up where it left off.
    Waiting {
        until: Instant,
    },
    Done,
}

/// Something for the MQTT client or the stream to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Publish {
        topic: String,
        payload: String,
        retain: bool,
    },
    Subscribe(String),
    Unsubscribe(String),
    Control(Control),
    /// Tell whoever's running the server.
    Warn(String),
}

impl Bridge {
    /// A bridge for `device`, playing the built-in effects and `dir`'s, with Home Assistant's
    /// discovery under `prefix`.
    pub fn new(device: Device, prefix: &str, dir: Option<Utf8PathBuf>) -> Result<Self, Error> {
        let catalog = Catalog::scan(dir.as_deref())?;
        let first = catalog.names().next().unwrap_or_default().to_owned();
        Ok(Self {
            topics: Topics::new(&device.id, prefix),
            device,
            dir,
            catalog,
            light: Light::off(first),
            restore: Restore::Pending,
            next_scan: None,
            scan_failing: false,
        })
    }

    pub fn topics(&self) -> &Topics {
        &self.topics
    }

    pub fn device(&self) -> &Device {
        &self.device
    }

    /// The broker accepted the connection, the first time or again.
    pub fn connected(&mut self, now: Instant) -> Vec<Action> {
        let mut actions = vec![
            Action::Subscribe(self.topics.command.clone()),
            Action::Subscribe(self.topics.home_assistant.clone()),
        ];
        if matches!(self.restore, Restore::Pending) {
            actions.push(Action::Subscribe(self.topics.state.clone()));
            self.restore = Restore::Waiting { until: now.checked_add(RESTORE_WAIT).unwrap_or(now) };
        }
        actions.extend(self.announce());
        actions
    }

    /// A message arrived on `topic`.
    pub fn received(&mut self, topic: &str, payload: &[u8]) -> Vec<Action> {
        if topic == self.topics.state {
            if !matches!(self.restore, Restore::Waiting { .. }) {
                return Vec::new();
            }
            let mut actions = Vec::new();
            let mut restored = self.light.clone();
            match Command::parse(payload) {
                Ok(command) => {
                    if let Err(e) = restored.apply(command, &self.catalog) {
                        actions.push(Action::Warn(format!("picking up where it left off: {e}")));
                    }
                }
                Err(e) => actions.push(Action::Warn(format!(
                    "can't read the light's last state, so starting off: {e}"
                ))),
            }
            self.light = restored;
            actions.extend(self.finish_restoring());
            return actions;
        }
        if topic == self.topics.command {
            let mut actions = self.finish_restoring();
            let before = self.light.clone();
            match Command::parse(payload) {
                Ok(command) => {
                    if let Err(e) = self.light.apply(command, &self.catalog) {
                        actions.push(Action::Warn(e.to_string()));
                    }
                }
                Err(e) => {
                    // Commands are JSON text; this only shows what came instead.
                    #[allow(clippy::disallowed_methods)]
                    let shown = String::from_utf8_lossy(payload);
                    actions.push(Action::Warn(format!("can't read the command {shown:?}: {e}")));
                }
            }
            actions.extend(self.controls(&before));
            actions.push(self.state());
            return actions;
        }
        if topic == self.topics.home_assistant && payload == b"online" {
            return self.announce();
        }
        Vec::new()
    }

    /// Time passed: stop waiting for the light's last state, and pick up changes to the
    /// effects folder.
    pub fn tick(&mut self, now: Instant) -> Vec<Action> {
        let mut actions = Vec::new();
        if let Restore::Waiting { until } = self.restore
            && now >= until
        {
            actions.extend(self.finish_restoring());
        }
        if self.next_scan.is_some_and(|at| now < at) {
            return actions;
        }
        self.next_scan = now.checked_add(RESCAN);
        match Catalog::scan(self.dir.as_deref()) {
            Ok(catalog) => {
                self.scan_failing = false;
                if catalog != self.catalog {
                    self.catalog = catalog;
                    actions.push(self.discovery());
                }
            }
            Err(e) => {
                if !self.scan_failing {
                    actions.push(Action::Warn(format!(
                        "{}; keeping the effects as they were",
                        causes(&e)
                    )));
                }
                self.scan_failing = true;
            }
        }
        actions
    }

    fn finish_restoring(&mut self) -> Vec<Action> {
        if !matches!(self.restore, Restore::Waiting { .. }) {
            return Vec::new();
        }
        self.restore = Restore::Done;
        // The stream starts as a light starts: off, at the default brightness.
        let start = Light::off(self.light.effect.clone());
        let mut actions = vec![Action::Unsubscribe(self.topics.state.clone())];
        actions.extend(self.controls(&start));
        actions.push(self.state());
        actions
    }

    /// What the stream needs to go from showing `before` to showing the light as it is.
    fn controls(&self, before: &Light) -> Vec<Action> {
        let mut actions = Vec::new();
        if self.light.brightness != before.brightness {
            actions.push(Action::Control(Control::Brightness(self.light.brightness)));
        }
        let switched = !before.on || before.effect != self.light.effect;
        if self.light.on && switched {
            match self.catalog.get(&self.light.effect) {
                Some(effect) => actions.push(Action::Control(Control::Play(effect.clone()))),
                None => actions.push(Action::Warn(format!(
                    "the effect {} is gone; keeping what's playing",
                    self.light.effect
                ))),
            }
        } else if before.on && !self.light.on {
            actions.push(Action::Control(Control::Dark));
        }
        actions
    }

    /// Discovery, availability, and the state once it's settled.
    fn announce(&self) -> Vec<Action> {
        let mut actions =
            vec![self.discovery(), self.publish(&self.topics.availability, "online".to_owned())];
        if matches!(self.restore, Restore::Done) {
            actions.push(self.state());
        }
        actions
    }

    fn discovery(&self) -> Action {
        self.publish(&self.topics.config, discovery(&self.device, &self.topics, &self.catalog))
    }

    fn state(&self) -> Action {
        self.publish(&self.topics.state, self.light.state())
    }

    fn publish(&self, topic: &str, payload: String) -> Action {
        Action::Publish { topic: topic.to_owned(), payload, retain: true }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use serde_json::json;

    use super::*;
    use crate::catalog::Effect;

    fn bridge() -> Bridge {
        let device =
            Device { id: "tree".to_owned(), name: "Tree".to_owned(), version: "v1".to_owned() };
        Bridge::new(device, "ha", None).unwrap()
    }

    /// A bridge that's connected and given up waiting for its last state.
    fn settled() -> (Bridge, Instant) {
        let mut bridge = bridge();
        let start = Instant::now();
        bridge.connected(start);
        bridge.tick(start + RESTORE_WAIT);
        (bridge, start)
    }

    fn published<'a>(actions: &'a [Action], topic: &str) -> Vec<&'a str> {
        actions
            .iter()
            .filter_map(|action| match action {
                Action::Publish { topic: t, payload, retain: true } if t == topic => {
                    Some(payload.as_str())
                }
                _ => None,
            })
            .collect()
    }

    fn state(actions: &[Action]) -> Value {
        let states = published(actions, "tree/state");
        assert_eq!(states.len(), 1, "{actions:?}");
        serde_json::from_str(states[0]).unwrap()
    }

    fn controls(actions: &[Action]) -> Vec<&Control> {
        actions
            .iter()
            .filter_map(|action| match action {
                Action::Control(control) => Some(control),
                _ => None,
            })
            .collect()
    }

    fn warnings(actions: &[Action]) -> Vec<&str> {
        actions
            .iter()
            .filter_map(|action| match action {
                Action::Warn(message) => Some(message.as_str()),
                _ => None,
            })
            .collect()
    }

    fn play(name: &str) -> Control {
        Control::Play(Effect::builtin(name).unwrap())
    }

    #[test]
    fn subscribes_and_announces_itself_on_connecting() {
        let mut bridge = bridge();
        assert_eq!(bridge.device().id, "tree");
        assert_eq!(bridge.topics().availability, "tree/availability");
        let actions = bridge.connected(Instant::now());
        assert_eq!(
            actions[..3],
            [
                Action::Subscribe("tree/set".to_owned()),
                Action::Subscribe("ha/status".to_owned()),
                Action::Subscribe("tree/state".to_owned()),
            ]
        );
        let discovery: Value =
            serde_json::from_str(published(&actions, "ha/light/tree/config")[0]).unwrap();
        assert_eq!(discovery["effect_list"][0], "cane");
        assert_eq!(published(&actions, "tree/availability"), ["online"]);
        assert!(published(&actions, "tree/state").is_empty(), "not until it's settled");
    }

    #[test]
    fn picks_up_where_it_left_off() {
        let mut bridge = bridge();
        bridge.connected(Instant::now());
        let last =
            json!({"state": "ON", "brightness": 200, "effect": "fire", "color_mode": "brightness"});
        let actions = bridge.received("tree/state", last.to_string().as_bytes());
        assert_eq!(actions[0], Action::Unsubscribe("tree/state".to_owned()));
        assert_eq!(controls(&actions), [&Control::Brightness(200), &play("fire")]);
        assert_eq!(state(&actions), last);
        assert!(bridge.received("tree/state", b"{}").is_empty(), "only once");
    }

    #[test]
    fn starts_off_with_no_last_state_to_pick_up() {
        let mut bridge = bridge();
        let start = Instant::now();
        bridge.connected(start);
        assert!(bridge.tick(start + RESTORE_WAIT / 2).is_empty());
        let actions = bridge.tick(start + RESTORE_WAIT);
        assert_eq!(actions[0], Action::Unsubscribe("tree/state".to_owned()));
        assert!(controls(&actions).is_empty(), "the stream starts dark");
        assert_eq!(state(&actions)["state"], "OFF");
        assert_eq!(state(&actions)["effect"], "cane");
    }

    #[test]
    fn starts_off_when_the_last_state_is_unreadable_and_says_why() {
        let mut bridge = bridge();
        bridge.connected(Instant::now());
        let actions = bridge.received("tree/state", b"garbage");
        assert!(warnings(&actions)[0].starts_with("can't read the light's last state"));
        assert_eq!(state(&actions)["state"], "OFF");

        let mut bridge = super::tests::bridge();
        bridge.connected(Instant::now());
        let actions = bridge.received("tree/state", br#"{"state": "ON", "effect": "gone"}"#);
        assert_eq!(
            warnings(&actions),
            ["picking up where it left off: there's no effect named gone"]
        );
        assert_eq!(controls(&actions), [&play("cane")]);
    }

    #[test]
    fn ignores_state_messages_it_didnt_wait_for() {
        assert!(bridge().received("tree/state", b"{}").is_empty());
        assert!(settled().0.received("tree/state", br#"{"state": "ON"}"#).is_empty());
    }

    #[test]
    fn plays_switches_and_goes_dark_as_commanded() {
        let (mut bridge, _) = settled();
        let actions = bridge.received("tree/set", br#"{"state": "ON"}"#);
        assert_eq!(controls(&actions), [&play("cane")]);
        assert_eq!(state(&actions)["state"], "ON");

        let actions = bridge.received("tree/set", br#"{"effect": "sun", "brightness": 10}"#);
        assert_eq!(controls(&actions), [&Control::Brightness(10), &play("sun")]);
        assert!(controls(&bridge.received("tree/set", br#"{"effect": "sun"}"#)).is_empty());

        let actions = bridge.received("tree/set", br#"{"state": "OFF", "effect": "snow"}"#);
        assert_eq!(controls(&actions), [&Control::Dark]);
        assert_eq!(state(&actions)["effect"], "snow");
        let actions = bridge.received("tree/set", br#"{"state": "OFF"}"#);
        assert!(controls(&actions).is_empty());
        assert_eq!(state(&actions)["state"], "OFF", "it still says so");
    }

    #[test]
    fn says_what_it_couldnt_do_and_does_the_rest() {
        let (mut bridge, _) = settled();
        let actions = bridge.received("tree/set", br#"{"state": "ON", "effect": "sparkle"}"#);
        assert_eq!(warnings(&actions), ["there's no effect named sparkle"]);
        assert_eq!(controls(&actions), [&play("cane")]);

        let actions = bridge.received("tree/set", b"ON");
        assert!(warnings(&actions)[0].starts_with("can't read the command \"ON\""), "{actions:?}");
        assert!(controls(&actions).is_empty());
        assert_eq!(state(&actions)["state"], "ON");
    }

    #[test]
    fn stops_waiting_for_its_last_state_when_commanded() {
        let mut bridge = bridge();
        bridge.connected(Instant::now());
        let actions = bridge.received("tree/set", br#"{"state": "ON"}"#);
        assert_eq!(actions[0], Action::Unsubscribe("tree/state".to_owned()));
        assert_eq!(controls(&actions), [&play("cane")]);
    }

    #[test]
    fn announces_itself_again_when_home_assistant_comes_online_or_it_reconnects() {
        let (mut bridge, start) = settled();
        let actions = bridge.received("ha/status", b"online");
        assert_eq!(published(&actions, "tree/availability"), ["online"]);
        assert_eq!(published(&actions, "ha/light/tree/config").len(), 1);
        assert_eq!(state(&actions)["state"], "OFF");
        assert!(bridge.received("ha/status", b"offline").is_empty());
        assert!(bridge.received("elsewhere", b"online").is_empty());

        let actions = bridge.connected(start + RESTORE_WAIT * 10);
        assert!(!actions.contains(&Action::Subscribe("tree/state".to_owned())), "restored once");
        assert_eq!(state(&actions)["state"], "OFF");
    }

    #[test]
    fn rediscovers_when_the_effects_folder_changes() {
        let dir = tempfile::tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(dir.path().to_owned()).unwrap();
        let device =
            Device { id: "tree".to_owned(), name: "Tree".to_owned(), version: "v1".to_owned() };
        let mut bridge = Bridge::new(device, "ha", Some(path.clone())).unwrap();
        let start = Instant::now();
        assert!(bridge.tick(start).is_empty(), "nothing changed");

        fs_err::write(path.join("aurora.fnl"), "(fn [] (values 0 0 0))").unwrap();
        assert!(bridge.tick(start + RESCAN / 2).is_empty(), "not time to look yet");
        let actions = bridge.tick(start + RESCAN);
        let discovery: Value =
            serde_json::from_str(published(&actions, "ha/light/tree/config")[0]).unwrap();
        assert_eq!(discovery["effect_list"][0], "aurora");

        drop(dir);
        let actions = bridge.tick(start + RESCAN * 2);
        assert_eq!(warnings(&actions).len(), 1);
        assert!(warnings(&actions)[0].ends_with("; keeping the effects as they were"));
        assert!(bridge.tick(start + RESCAN * 3).is_empty(), "said once");
    }

    #[test]
    fn keeps_playing_when_the_effect_to_switch_to_is_gone() {
        let dir = tempfile::tempdir().unwrap();
        let path = Utf8PathBuf::from_path_buf(dir.path().to_owned()).unwrap();
        fs_err::write(path.join("aurora.fnl"), "(fn [] (values 0 0 0))").unwrap();
        let device =
            Device { id: "tree".to_owned(), name: "Tree".to_owned(), version: "v1".to_owned() };
        let mut bridge = Bridge::new(device, "ha", Some(path.clone())).unwrap();
        let start = Instant::now();
        bridge.connected(start);
        bridge.tick(start + RESTORE_WAIT);
        bridge.received("tree/set", br#"{"effect": "aurora"}"#);
        fs_err::remove_file(path.join("aurora.fnl")).unwrap();
        bridge.tick(start + RESCAN * 2);

        let actions = bridge.received("tree/set", br#"{"state": "ON"}"#);
        assert_eq!(warnings(&actions), ["the effect aurora is gone; keeping what's playing"]);
        assert!(controls(&actions).is_empty());
    }

    #[test]
    fn reports_an_effects_folder_it_cant_read() {
        let device =
            Device { id: "tree".to_owned(), name: "Tree".to_owned(), version: "v1".to_owned() };
        assert!(Bridge::new(device, "ha", Some("no/such/dir".into())).is_err());
    }
}

//! The tree as a Home Assistant light: its state, the commands that change it, and the MQTT
//! messages that describe it, in Home Assistant's JSON schema for MQTT lights.

use serde::Deserialize;
use serde_json::json;

use crate::catalog::Catalog;

/// The brightness a light starts at with no state to pick up, a quarter of full.
pub const DEFAULT_BRIGHTNESS: u8 = 64;

/// What the tree is showing: on or off, how bright, and which effect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Light {
    pub on: bool,
    /// Scale for the colors sent to WLED, 0 to 255.
    pub brightness: u8,
    pub effect: String,
}

/// A change Home Assistant asked for. Each field is optional, and a missing one stays as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Command {
    state: Option<Power>,
    brightness: Option<u8>,
    effect: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
enum Power {
    #[serde(rename = "ON")]
    On,
    #[serde(rename = "OFF")]
    Off,
}

/// Part of a command that couldn't apply.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Rejected {
    #[error("there's no effect named {0}")]
    UnknownEffect(String),
}

impl Command {
    /// A command's JSON, or the light's own state message, which has the same fields.
    pub fn parse(payload: &[u8]) -> Result<Self, serde_json::Error> {
        serde_json::from_slice(payload)
    }
}

impl Light {
    /// Off, at the default brightness, ready to play `effect`.
    pub fn off(effect: String) -> Self {
        Self { on: false, brightness: DEFAULT_BRIGHTNESS, effect }
    }

    /// Apply every field of `command` that can apply; an effect not in `catalog` can't, and
    /// the rest of the command still applies.
    pub fn apply(&mut self, command: Command, catalog: &Catalog) -> Result<(), Rejected> {
        if let Some(power) = command.state {
            self.on = power == Power::On;
        }
        if let Some(brightness) = command.brightness {
            self.brightness = brightness;
        }
        match command.effect {
            Some(effect) if catalog.get(&effect).is_none() => {
                return Err(Rejected::UnknownEffect(effect));
            }
            Some(effect) => self.effect = effect,
            None => {}
        }
        Ok(())
    }

    /// The state message for Home Assistant.
    pub fn state(&self) -> String {
        json!({
            "state": if self.on { "ON" } else { "OFF" },
            "brightness": self.brightness,
            "effect": self.effect,
            "color_mode": "brightness",
        })
        .to_string()
    }
}

/// The MQTT topics for one light, from its id and Home Assistant's discovery prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Topics {
    pub config: String,
    pub command: String,
    pub state: String,
    pub availability: String,
    /// Where Home Assistant says it's online, after it starts.
    pub home_assistant: String,
}

impl Topics {
    pub fn new(id: &str, prefix: &str) -> Self {
        Self {
            config: format!("{prefix}/light/{id}/config"),
            command: format!("{id}/set"),
            state: format!("{id}/state"),
            availability: format!("{id}/availability"),
            home_assistant: format!("{prefix}/status"),
        }
    }
}

/// What Home Assistant shows the light as part of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// Names the topics and the light's unique id; letters, digits, `_`, and `-`.
    pub id: String,
    pub name: String,
    pub version: String,
}

/// The discovery message, which tells Home Assistant the light exists and what it can do.
pub fn discovery(device: &Device, topics: &Topics, catalog: &Catalog) -> String {
    json!({
        // The device's main feature, so Home Assistant names the light after the device.
        "name": null,
        "unique_id": device.id,
        "schema": "json",
        "command_topic": topics.command,
        "state_topic": topics.state,
        "availability_topic": topics.availability,
        "supported_color_modes": ["brightness"],
        "effect": true,
        "effect_list": catalog.names().collect::<Vec<_>>(),
        "device": {
            "identifiers": [device.id],
            "name": device.name,
            "model": "firmament-server",
            "sw_version": device.version,
        },
        "origin": { "name": "firmament-server", "sw": device.version },
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    fn command(json: &str) -> Command {
        Command::parse(json.as_bytes()).unwrap()
    }

    fn applied(json: &str) -> (Light, Result<(), Rejected>) {
        let mut light = Light::off("rainbow".to_owned());
        let result = light.apply(command(json), &Catalog::builtin());
        (light, result)
    }

    #[test]
    fn starts_off_at_a_quarter_brightness() {
        assert_eq!(
            Light::off("sun".to_owned()),
            Light { on: false, brightness: 64, effect: "sun".to_owned() }
        );
    }

    #[test]
    fn applies_each_field_a_command_has() {
        let on = Light { on: true, brightness: 64, effect: "rainbow".to_owned() };
        assert_eq!(applied(r#"{"state": "ON"}"#), (on.clone(), Ok(())));
        assert_eq!(
            applied(r#"{"state": "ON", "brightness": 255, "effect": "fire", "transition": 2}"#),
            (Light { on: true, brightness: 255, effect: "fire".to_owned() }, Ok(()))
        );
        assert_eq!(applied(r#"{"brightness": 0}"#).0.brightness, 0);
        assert_eq!(applied("{}").0, Light::off("rainbow".to_owned()));

        let mut light = on;
        light.apply(command(r#"{"state": "OFF"}"#), &Catalog::builtin()).unwrap();
        assert!(!light.on);
    }

    #[test]
    fn applies_the_rest_of_a_command_with_an_unknown_effect() {
        let (light, result) = applied(r#"{"state": "ON", "effect": "sparkle"}"#);
        assert_eq!(result, Err(Rejected::UnknownEffect("sparkle".to_owned())));
        assert_eq!((light.on, light.effect.as_str()), (true, "rainbow"));
        assert_eq!(result.unwrap_err().to_string(), "there's no effect named sparkle");
    }

    #[test]
    fn rejects_commands_that_arent_its_json() {
        for payload in ["", "ON", r#"{"state": "on"}"#, r#"{"brightness": 256}"#, "[]"] {
            assert!(Command::parse(payload.as_bytes()).is_err(), "{payload}");
        }
    }

    #[test]
    fn reads_back_its_own_state() {
        let light = Light { on: true, brightness: 99, effect: "snow".to_owned() };
        let state: Value = serde_json::from_str(&light.state()).unwrap();
        assert_eq!(
            state,
            json!({"state": "ON", "brightness": 99, "effect": "snow", "color_mode": "brightness"})
        );
        let mut restored = Light::off("rainbow".to_owned());
        restored.apply(command(&light.state()), &Catalog::builtin()).unwrap();
        assert_eq!(restored, light);
        let off: Value = serde_json::from_str(&Light::off("sun".to_owned()).state()).unwrap();
        assert_eq!(off["state"], "OFF");
    }

    #[test]
    fn names_its_topics_after_the_id() {
        assert_eq!(
            Topics::new("tree", "homeassistant"),
            Topics {
                config: "homeassistant/light/tree/config".to_owned(),
                command: "tree/set".to_owned(),
                state: "tree/state".to_owned(),
                availability: "tree/availability".to_owned(),
                home_assistant: "homeassistant/status".to_owned(),
            }
        );
    }

    #[test]
    fn discovers_as_a_brightness_light_with_the_catalogs_effects() {
        let device =
            Device { id: "tree".to_owned(), name: "Tree".to_owned(), version: "v1".to_owned() };
        let topics = Topics::new("tree", "ha");
        let discovery: Value =
            serde_json::from_str(&discovery(&device, &topics, &Catalog::builtin())).unwrap();
        assert_eq!(
            discovery,
            json!({
                "name": null,
                "unique_id": "tree",
                "schema": "json",
                "command_topic": "tree/set",
                "state_topic": "tree/state",
                "availability_topic": "tree/availability",
                "supported_color_modes": ["brightness"],
                "effect": true,
                "effect_list": Catalog::builtin().names().collect::<Vec<_>>(),
                "device": {
                    "identifiers": ["tree"],
                    "name": "Tree",
                    "model": "firmament-server",
                    "sw_version": "v1",
                },
                "origin": {"name": "firmament-server", "sw": "v1"},
            })
        );
    }
}

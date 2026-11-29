# Home Assistant MQTT setup

How to set up the MQTT broker on Home Assistant OS so `firmament-server serve`
shows up there as a light. Home Assistant now calls add-ons "apps". Steps
follow the Mosquitto app's docs and the MQTT integration's docs (2026-11-29).
Nothing here has been tried on this Home Assistant yet.

## Set up the broker

1. Go to **Settings → Apps → Install app**, find **Mosquitto broker**, and
   install it. Start it, and give it a couple of minutes; its log shows when
   it's up.
2. Go to **Settings → Devices & services**. **MQTT** appears at the top as a
   discovered integration. Select it and submit. Discovery is on by default,
   under the `homeassistant` prefix that `serve` uses.
3. Give the server a login of its own. In the app's **Configuration** tab,
   add it under `logins`, save, and restart the app:

   ```yaml
   logins:
     - username: firmament
       password: <a long random one>
   ```

   The broker doesn't take anonymous logins, and `homeassistant` and
   `addons` are reserved names.

The broker also takes Home Assistant's users as logins, which is what the
app's docs suggest. A local login is better for the server: a Home Assistant
user's password also opens Home Assistant's web UI and API, and the server's
password sits on another machine. A local login lives in the app's config
as plain text, unless it's hashed first. Without ACLs, any login can still
read and write every topic.

To hash it, run the app's own `pw`, from mosquitto-go-auth 3.0.0, on any
machine with Nix:

```sh
nix shell nixpkgs#go -c go run github.com/iegomez/mosquitto-go-auth/pw-gen@3.0.0 -p '…'
```

Use the `PBKDF2$sha512$100000$…` line it prints, quoted, as `password`, and
add `password_pre_hashed: true`. The app runs `pw -p` on every password that
isn't marked pre-hashed when it starts, so the result is the same
([its Dockerfile and startup script](https://github.com/home-assistant/app-mosquitto)).

The broker listens on 1883, at Home Assistant's address. The app's docs don't
say whether that port is open to other machines; if `serve` can't connect,
check the ports on the app's **Configuration** tab.

## Try the server against it

Use a test id and name, so the trial doesn't leave the real light's topics
behind. From `firmament/server`, in the dev shell:

```sh
FIRMAMENT_MQTT_PASSWORD='…' cargo run --release --no-default-features -- serve \
  --map ../../data/4963c64bd2/leds.csv --host <wled-ip> \
  --mqtt mqtt://<home-assistant-ip>:1883 --mqtt-username firmament \
  --id firmament-test --name "Tree (test)"
```

**Tree (test)** shows up under the MQTT integration, with a light that has
brightness and the effect list. The integration's **Configure** page can
listen to a topic, such as `firmament-test/#`, and publish a packet, which
does what `mosquitto_pub` does.

## Clean up after a trial

Discovery and state are retained messages, so the light outlives the
server. Delete the device in Home Assistant, then publish empty retained
messages to clear both:

```sh
mosquitto_pub -h <home-assistant-ip> -u firmament -P '…' -r -n \
  -t homeassistant/light/firmament-test/config
mosquitto_pub -h <home-assistant-ip> -u firmament -P '…' -r -n \
  -t firmament-test/state
```

## Sources

- [Mosquitto app docs](https://github.com/home-assistant/addons/blob/master/mosquitto/DOCS.md)
- [MQTT integration](https://www.home-assistant.io/integrations/mqtt/)

# firmament-server

`firmament-server` plays effects on a mapped string of LEDs. It reads a
positions file in the [`leds.csv`](../SPEC.md#led-positions) format, works
out a color for every LED each frame, and streams the frames to WLED over
DDP. It runs in two ways:

- `stream` plays one effect from the command line, on WLED, in a 3D preview,
  or both.
- `serve` runs unattended and shows the tree in Home Assistant as a light.

To make a positions file, see [Find the LED positions](../README.md#find-the-led-positions).

## Install

Each push to `main` that passes CI and changes `server/` publishes binaries
for macOS on Apple silicon and for Linux on x86-64 and ARM to
[GitHub Releases](https://github.com/kejadlen/glowdown/releases), tagged
`firmament-server-v<date>-<time>+<commit>`. It also publishes a Docker image;
see [Run it in Docker](#run-it-in-docker).

The commands below build from source with `cargo run --release --`, run from
this directory inside the repository's dev shell (`nix develop ../..`). With
a release binary, run `firmament-server` in its place. `cargo build
--no-default-features` leaves out the 3D preview and builds much faster.

## Stream an effect

Play an effect on WLED and in a 3D preview:

```sh
cargo run --release -- stream rainbow --map ../leds.csv --host wled.local --preview
```

Leave out `--host` to only preview, or `--preview` to only light the LEDs.
The first argument is a [built-in effect](#built-in-effects)'s name or a path
to an effect file. The server reloads a file each time you save it.

`stream` takes the following options:

| Flag | Default | Meaning |
| --- | --- | --- |
| `--map` | required | The positions file. |
| `--host` | required without `--preview` | WLED's hostname or IP address. |
| `--port` | 4048 | WLED's DDP port. |
| `--preview` | off | Show the effect in [Rerun](https://rerun.io)'s viewer. |
| `--occlude` | off | With `--preview`, hide the LEDs behind the tree. |
| `--brightness` | 64 | Scale the colors sent to WLED, from 0 to 255. The preview always shows full colors. |
| `--fps` | 30 | Frames per second, from 1 to 60. |

`--preview` starts the `rerun` command, so Rerun's viewer must be on your
PATH. The dev shell has it, except on Intel Macs, where `cargo install
rerun-cli` installs it. The preview colors each LED by how the solver placed
it, as [Check the map](../README.md#check-the-map) describes, and shows a
lit LED flat rather than shaded.

`--occlude` draws a solid cone just inside the tree's surface, so the effect
reads as it would from one side. The cone is inset 8 cm, because a quarter
of a real tree's LEDs sit that deep in the branches, so the deepest few LEDs
end up inside it and don't show.

If an effect file fails to load or raises an error, the server prints the
error with the Fennel file and line, and keeps playing the last version that
worked. If WLED stops answering, the server says so once, keeps playing, and
tries again every second, looking up the hostname again each time.

## Built-in effects

The files in [`effects/`](effects/) are built into the server, so `stream`
and `serve` can play them by name from any directory. Most of them double as
map checks: an LED mapped wrong lights out of step with its neighbors, and
each effect shows a different kind of error.

| Effect | What it does | A wrong LED shows a bad |
| --- | --- | --- |
| `cane` | Turns diagonal candy-cane stripes around the tree. | angle |
| `drift` | Drifts blobs of color through the tree like a lava lamp. | position |
| `fill` | Pours wavy light down from the apex, froths, and draws it back up. Set `from-top` to `false` to fill from the base like water. | position |
| `fire` | Sends flames up from the base. | height |
| `fireflies` | Sends a few blinking glints wandering over the tree's surface. | angle or height |
| `fireworks` | Bursts shells of light from points inside the tree. | depth |
| `heart` | Projects a beating heart onto the side facing where the capture started. | — |
| `rainbow` | Climbs a rainbow up the tree by height. | height |
| `ring` | Turns a tilted ring through the middle of the tree like a spun coin. | — |
| `ripples` | Sends rings out from two drifting sources, turning white where they cross. | depth |
| `shuffle` | Plays the others in a random order, 30 s each, crossfading between them. | — |
| `snow` | Drifts flakes down over the tree. | height |
| `snowbank` | Piles snow into a bank that rises from the base, then melts away. | height |
| `sun` | Circles a sun around the tree, lighting the side facing it. | angle |
| `sweep` | Runs tilted planes through the tree from five directions. | position |
| `waterfall` | Pours slugs of water down the tree, speeding up into foam at the base. | height |

To check a new map, start with `sweep`, which catches an error in any
direction, then `cane` for angles and `fireworks` for depth. Edit
`shuffle.fnl`'s `playlist` to choose what it plays. The server reloads
`shuffle.fnl` when it changes, but not the effects in its playlist.

## Write an effect

An effect is a [Fennel](https://fennel-lang.org) file that ends with a
`color` function, or a table holding it. `color` gets one LED and the time in
seconds since the effect started, and returns red, green, and blue from 0 to
255 with `values`. The server clamps values outside that range. This effect
fills the tree from the base once a second:

```fennel
(fn color [led t]
  (if (< led.h (% t 1)) (values 255 80 0) (values 0 0 0)))

{: color}
```

`led` has the following fields:

| Field | Meaning |
| --- | --- |
| `index` | The LED's index. |
| `x`, `y`, `z` | Position in meters. Seen from where the capture started, x points right, y up, and z back toward the camera. |
| `h` | Height, from 0 at the lowest LED to 1 at the highest. |
| `r` | Distance from the axis, from 0 to 1 at the farthest LED. |
| `theta` | Angle around the axis in radians, from -π to π. 0 faces where the capture started, and the angle increases to the right, clockwise seen from above. |
| `nx`, `ny`, `nz` | Position centered on the LEDs and scaled so the largest span is -1 to 1, keeping proportions. |
| `views` | How many observations placed the LED. 0 means interpolated. |
| `suspect` | Whether the solver dropped the LED's placement as too far from its neighbors. |
| `extrapolated` | Whether the position was extended past the end of the string. |

The axis is the tree's, through the apex and the center of its base, when
the positions file has a fitted cone. Otherwise it's a vertical line through
the middle of the LEDs.

The server never lights an extrapolated LED, because its position is a guess
past the end of the string. It sends black whatever the effect returns. The
ranges of `h`, `r`, and `nx`, `ny`, `nz` span only the LEDs that can light,
so a long guess past the end doesn't squash the rest of the map.

### Use the effect libraries

`require` finds Fennel modules beside the effect file first, then the
built-in ones in [`effects/lib/`](effects/lib/):

| Module | Provides |
| --- | --- |
| `lib.noise` | `noise`, a smooth 3D field from 0 to 1. |
| `lib.color` | `hsv->rgb`, and `mix` to blend two colors. |
| `lib.random` | `random` and `uniform`, which return the same value for the same arguments. |

Sample `noise` at each LED's `nx`, `ny`, `nz` to get a pattern that's
coherent across the tree: LEDs close in the room get similar values, however
far apart they are on the string. `drift`, `fire`, and `fill` work this way.

```fennel
(local {: noise} (require :lib.noise))
```

`random` makes an effect's random choices repeat at the same moment every
time it plays.

## Control the tree from Home Assistant

`serve` shows the tree in Home Assistant as a light, with on and off,
brightness, and an effect list. It connects to an MQTT broker, such as the
Mosquitto add-on, and announces the light with
[MQTT discovery](https://www.home-assistant.io/integrations/mqtt/#mqtt-discovery),
so the light appears without editing Home Assistant's configuration:

```sh
FIRMAMENT_MQTT_PASSWORD=… cargo run --release -- serve --map ../leds.csv \
  --host 192.168.1.50 --mqtt mqtt://homeassistant.local:1883 --mqtt-username firmament
```

Each setting is a flag or an environment variable:

| Flag | Environment variable | Default |
| --- | --- | --- |
| `--map` | `FIRMAMENT_MAP` | required |
| `--host` | `FIRMAMENT_WLED_HOST` | required |
| `--port` | `FIRMAMENT_WLED_PORT` | 4048 |
| `--mqtt` | `FIRMAMENT_MQTT_URL` | required, as `mqtt://host:port` |
| `--mqtt-username` | `FIRMAMENT_MQTT_USERNAME` | none |
| `--mqtt-password` | `FIRMAMENT_MQTT_PASSWORD` | none |
| `--effects` | `FIRMAMENT_EFFECTS` | none |
| `--id` | `FIRMAMENT_ID` | `firmament` |
| `--name` | `FIRMAMENT_NAME` | `Tree` |
| `--discovery-prefix` | `FIRMAMENT_DISCOVERY_PREFIX` | `homeassistant` |
| `--fps` | `FIRMAMENT_FPS` | 30 |

Set the password in the environment, so it stays out of the process list.
The server doesn't support `mqtts://`. `--id` names the light's topics, such
as `firmament/set` and `firmament/state`, and its unique id in Home
Assistant, so give each tree its own. It takes letters, digits, `_`, and `-`.

The effect list is the built-in effects plus the `.fnl` files directly in
the `--effects` folder, named by file name without `.fnl`. A file named like
a built-in effect replaces it. The server checks the folder every 5 seconds
and updates the list in Home Assistant when it changes. An effect plays from
its start when you pick it, and an effect file reloads as you edit it.

Turning the light off sends one black frame and stops sending, so WLED goes
back to its own state 2.5 s later. The server keeps its state in a retained
MQTT message and picks up where it left off when it restarts. With no state
to pick up, it starts off, at brightness 64, with the first effect in the
list. When the server stops, the broker marks the light unavailable.

If WLED or the broker stops answering, the server logs a warning, keeps
trying every second, and logs an error if it's still failing 5 minutes
later. Set `SENTRY_DSN` to report to [Sentry](https://sentry.io): errors,
panics, and failures that stop the server become Sentry events, with the
warnings and info logged before each one. Without `SENTRY_DSN`, the server
sends nothing.

### Try it without Home Assistant

The dev shell has Mosquitto, a broker with command-line clients. In one
terminal, start a broker, which accepts anonymous clients from this machine:

```sh
mosquitto
```

In another, serve against it:

```sh
cargo run --release --no-default-features -- serve --map ../leds.csv \
  --host 192.168.1.50 --mqtt mqtt://127.0.0.1:1883
```

Then play Home Assistant's part. Watch what the light publishes, and send it
commands:

```sh
mosquitto_sub -v -t 'firmament/#' -t 'homeassistant/light/firmament/config'
mosquitto_pub -t firmament/set -m '{"state": "ON", "effect": "sun", "brightness": 128}'
mosquitto_pub -t firmament/set -m '{"state": "OFF"}'
```

### Run it in Docker

Each release publishes an image for x86-64 and ARM Linux,
`ghcr.io/kejadlen/glowdown/firmament-server`, tagged `latest` and with the
release's version, with the `+` turned into a `-`. The image runs `serve`,
reads the map from `/data/leds.csv`, and has the built-in effects.

1. Copy [`compose.yaml`](compose.yaml) beside your `leds.csv`.
2. Fill in the addresses of WLED and the broker. Use IP addresses, because
   `.local` names don't resolve inside Docker's network.
3. Start it:

   ```sh
   FIRMAMENT_MQTT_PASSWORD=… docker compose up -d
   ```

To add effects of your own, mount a folder and set `FIRMAMENT_EFFECTS`, as
the comments in `compose.yaml` show. `docker stop` stops the server cleanly.
GitHub makes a new package private, so either make it public in the
package's settings or run `docker login ghcr.io` before pulling.

## Develop

`just` formats, lints, and fails below 100% line coverage of the library.
`just mutants` runs mutation testing. Both need [just](https://just.systems),
[grcov](https://github.com/mozilla/grcov), and
[cargo-mutants](https://mutants.rs), which the dev shell has.

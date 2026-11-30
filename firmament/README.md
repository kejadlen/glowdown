# firmament

A mapping app for finding where each LED on a string is in 3D space, built
around an iPhone Pro (ARKit + LiDAR) and a WLED-driven string.

The name: a sky full of points of light, each with a coordinate.

## Status

The pattern player is built and checked on a single strand. The solver maps a
Stray Scanner recording, standing in for the iPhone recorder, and fits a cone
to a tree's LEDs. The Rust server plays Fennel effect files from the solver's
positions file, and `firmament ledmap` exports it as a WLED 2D ledmap. Bundle
adjustment, the other exporters, and a native recorder are design only. See
[`DESIGN.md`](DESIGN.md) for the plan and [`SPEC.md`](SPEC.md) for the pattern
and session format, and the [top-level README](../README.md#map-the-leds) for
mapping end to end.

## Run the pattern player

The repository's Nix flake provides Python and uv. From this directory:

```sh
nix develop ..
uv run firmament play --host wled.local --leds 300
```

Replace `wled.local` with your WLED's hostname or IP address. `play` loops the
ID pattern until you press Ctrl-C, then turns the LEDs off.
WLED goes back to its own effect 2.5 s later. Add `--log player.jsonl` to
record each slot sent.

To check the wiring, light one LED or one 50-LED strand:

```sh
uv run firmament light --host wled.local --leds 500 --index 250
uv run firmament light --host wled.local --leds 500 --strand 5
```

`--level` sets the brightness of a lit LED, from 0 to 255 (default 32).

## Find the LED positions

`solve` reads a [Stray Scanner](https://github.com/strayrobots/scanner)
recording of the ID pattern and writes a positions file in the
[`leds.csv`](SPEC.md#led-positions) format:

```sh
uv run firmament solve ../data/fb770bb311 --leds 50
```

`--leds` must match the count the pattern was played on. The file goes in the
recording's folder unless `--out` names another path. `solve` finds each LED
lit in a cycle's all-on slot and places it from its depth and the camera pose.
Then it follows that point through the rest of the cycle to read the LED's
ID. Each cycle that reads an LED's ID counts as one view.

Then `solve` cleans up what it placed:

- A placed LED more than 0.5 m from both placed neighbors on its strand is
  dropped and interpolated instead. `solve` names the dropped LEDs.
- The remaining placed LEDs are fit with a cone. If they don't form one, as
  on a single strand, `solve` says so and interpolates along straight lines.
- An LED `solve` never read is interpolated from the placed LEDs on either
  side of it and moved onto the cone's surface when there is one. The
  strands are one continuous string, so that holds across strand boundaries
  too. Only past either end of the whole string is an LED extended on a
  straight line instead, and marked `extrapolated`.

`--strand-length` (default 50) sets where strands start, which decides
which LEDs count as neighbors in the first rule.

To drop a placement by hand, pass a file of LED indices, one per line, with
`#` comments. Each rejected LED is interpolated from its neighbors as if it
had never been read:

```sh
uv run firmament solve ../data/fb770bb311 --leds 50 --reject reject.txt
```

## Play an effect

[`server/`](server/) holds `firmament-server`, which plays an effect on the
mapped LEDs. An effect is a [Fennel](https://fennel-lang.org) file that ends
with a `color` function, or a table holding it. `color` gets one LED and the
time in seconds since the stream started, and returns red, green, and blue
from 0 to 255 with `values`; values outside that range are clamped.

```fennel
(fn color [led t]
  (if (< led.h (% t 1)) (values 255 80 0) (values 0 0 0)))

{: color}
```

Directions are from where the capture started: x points right, y up, and z
back toward the camera. `led` has the following fields:

| Field | Meaning |
| --- | --- |
| `index` | The LED's index. |
| `x`, `y`, `z` | Position in meters. |
| `h` | Height, 0 at the lowest LED to 1 at the highest. |
| `r` | Distance from the map's axis, 0 to 1 at the farthest LED. |
| `theta` | Angle around the axis in radians, -π to π. 0 faces where the capture started, and it increases to the right. |
| `nx`, `ny`, `nz` | Position centered on the LEDs and scaled so the largest span is -1 to 1, keeping proportions. |
| `views` | How many observations placed the LED; 0 means interpolated. |
| `suspect` | Whether the solver dropped the LED's placement as too far from its neighbors. |
| `extrapolated` | Whether the position was extended past the end of the string. |

An extrapolated LED is never lit: its position is a guess past the end of
the string, so the server sends black for it whatever the effect returns.
The ranges above span only the LEDs that can light, so a long guess past the
end doesn't squash the rest of the map.

The axis is the tree's, through the apex and the center of its base, when the
positions file has a fitted cone, and otherwise a vertical line through the
middle of the LEDs. Seen from above, `theta` increases clockwise.

Stream an effect to WLED, to a 3D preview in [Rerun](https://rerun.io)'s
viewer, or both, using a positions file in the
[`leds.csv`](SPEC.md#led-positions) format. From `server/`:

```sh
cargo run --release -- stream effects/rainbow.fnl --map ../leds.csv --host wled.local --preview
```

Leave out `--host` to only preview, or `--preview` to only light the LEDs.
The effects in `effects/` are also built into the server, so `stream
rainbow` plays the built-in rainbow from any directory. Pass a path to play
a file, which the server reloads as you edit it.
`--preview` starts the `rerun` command, so it needs Rerun's viewer on your
PATH; the dev shell has it, except on Intel Macs, where `cargo install
rerun-cli` does. The preview draws the LEDs the solver saw as gray dots, and
each kind of guess in its own color, flat when lit rather than shaded:

| Group | Color | Position is |
| --- | --- | --- |
| `seen` | gray | placed from the recording |
| `interpolated` | purple | interpolated between placed LEDs, on the cone if there is one |
| `extrapolated` | orange | extended past either end of the string, on a straight line; never lit |
| `suspect` | red | placed, then dropped as too far from its neighbors, and interpolated |

Each group is logged under `leds/<group>` and `sockets/<group>`, so you can
hide it in the viewer's blueprint panel. Hovering over a dot shows its index,
and for a placed LED its view count. When the file has a cone, its surface is
drawn as a green wireframe, so an LED off the tree shows as off the tree.

`--occlude` also draws a solid cone just inside that surface, so the LEDs
behind the tree are hidden and the effect reads as it would from one side.
It's inset 8 cm, because a quarter of a real tree's LEDs sit that deep in the
branches; the deepest few end up inside it and don't show.

To look at a map on its own, without an effect running, from this directory:

```sh
uv run firmament preview ../data/fb770bb311/leds.csv
```

It shows the same dots with the fitted cone, if the file has one. Hover
over a dot for its index; `--labels` draws every index on screen.

To see the map in motion, with the tree hiding its far side:

```sh
cargo run --release -- stream effects/cane.fnl --map ../leds.csv --preview --occlude
```

`effects/sweep.fnl` runs tilted planes through
the tree from five directions. An LED that's mapped wrong flashes out of
step with its neighbors as a plane passes it. `effects/cane.fnl` is a
rotating candy cane, whose diagonal stripes depend on each LED's angle
around the cone's axis, so a wrongly mapped angle breaks a stripe.
`effects/fireworks.fnl` bursts shells of light from points inside the
tree, so a wrongly mapped depth lights out of turn as a shell passes.
`effects/sun.fnl` circles a sun around the tree, lighting the side facing
it and leaving the far side in shadow. `effects/drift.fnl` is a lava lamp,
`effects/fire.fnl` sends flames up from the base, and `effects/fill.fnl`
pours wavy light down from the apex, froths, and draws it back up, or
fills from the base like water with `from-top` set to `false`. All three
sample `noise` from `effects/lib/noise.fnl`, a smooth 3D field from 0 to 1,
at each LED's `nx`, `ny`, `nz`, so LEDs close in the room match however far
apart they are on the string. Any effect can load it with
`(local {: noise} (require :lib.noise))`; `require` finds Fennel modules
beside the effect file first, then the built-in ones in `effects/lib/`.
`effects/fireflies.fnl` sends a few blinking glints wandering over the
tree's surface, and `effects/snow.fnl` drifts flakes down over it.
`effects/snowbank.fnl` piles those flakes into a bank that rises from the
base, then melts away. `effects/waterfall.fnl` pours slugs of water down
the tree, speeding up as they fall, into foam that flares as each one lands.
`effects/ripples.fnl` sends rings out from two drifting sources inside the
tree, which turn white where they cross. `effects/ring.fnl` turns a tilted
ring through the middle of the tree like a spun coin, around an axis that
wanders from upright. `effects/heart.fnl` projects a beating heart onto
the side facing where the capture started. At about
10 cm between LEDs, only a big shape with no thin parts reads; a star's
points fall between them. `effects/shuffle.fnl` plays the rest in a random
order, 30 s each, crossfading between them; edit its `playlist` to choose
which.

The server reloads the effect each time you save it. If a save fails to load
or raises an error, the server prints the error, with the Fennel file and
line, and keeps playing the last version that worked. If WLED stops
answering, the server says so once, keeps playing, and tries again every
second, looking up the hostname again each time. `--brightness` scales
the colors sent to WLED, from 0 to 255 (default 64); the preview always shows
full colors. `--fps` sets the frame rate (default 30).
`cargo build --no-default-features` leaves the preview out, and builds much
faster.

Each push to `main` that passes CI and changes `server/` publishes
binaries for macOS on Apple silicon and for Linux on x86-64 and ARM to
[GitHub Releases](https://github.com/kejadlen/glowdown/releases), tagged
`firmament-server-v<date>-<time>+<commit>`.

## Control the tree from Home Assistant

`firmament-server serve` runs unattended and shows the tree in Home
Assistant as a light, with on and off, brightness, and an effect list. It
connects to an MQTT broker, such as the Mosquitto add-on, and announces the
light with
[MQTT discovery](https://www.home-assistant.io/integrations/mqtt/#mqtt-discovery),
so the light appears without editing Home Assistant's configuration. From
`server/`:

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
`mqtts://` isn't supported. `--id` names the light's topics, such as
`firmament/set` and `firmament/state`, and its unique id in Home Assistant;
give each tree its own.

The effect list is the built-in effects plus the `.fnl` files directly in
`--effects`, by file name without `.fnl`. A file named like a built-in
effect replaces it. The server looks at the folder every 5 seconds and
updates the list in Home Assistant when it changes. An effect plays from its
start when you pick it, and an effect file reloads as you edit it.

Turning the light off sends one black frame and stops sending, so WLED goes
back to its own state 2.5 s later. The server keeps its state in a retained
MQTT message, and picks up where it left off when it restarts. With no state
to pick up, it starts off, at brightness 64, with the first effect in the
list. If WLED or the broker stops answering, the server logs a warning,
keeps trying every second, and logs an error if it's still failing 5
minutes later. When the server stops, the broker marks the light
unavailable.

Set `SENTRY_DSN` to report to [Sentry](https://sentry.io). Errors, panics,
and failures that stop the server become Sentry events, and the warnings and
info logged before each one go with it. Without `SENTRY_DSN`, nothing is
sent.

### Try it without Home Assistant

The dev shell has Mosquitto, a broker with command-line clients. In one
terminal, start a broker, which takes anonymous clients from this machine:

```sh
mosquitto
```

In another, from `server/`, serve against it:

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

Each release also publishes an image for x86-64 and ARM Linux,
`ghcr.io/kejadlen/glowdown/firmament-server`, tagged `latest` and with the
release's version, the `+` turned into a `-`. It runs `serve`, reads the map
from `/data/leds.csv`, and has the built-in effects. Copy
[`server/compose.yaml`](server/compose.yaml) beside your `leds.csv`, fill in
the addresses, and start it:

```sh
FIRMAMENT_MQTT_PASSWORD=… docker compose up -d
```

Use IP addresses for WLED and the broker: `.local` names don't resolve
inside Docker's network. To add effects of your own, mount a folder and set
`FIRMAMENT_EFFECTS`, as the comments in `compose.yaml` show. `docker stop`
stops the server cleanly. GitHub makes a new package private, so either make
it public in the package's settings or `docker login ghcr.io` before pulling.

## Load the map into WLED

`ledmap` unwraps a positions file into a WLED 2D ledmap, so WLED's own 2D
effects wrap around the tree when the server isn't streaming. From this
directory:

```sh
uv run firmament ledmap ../data/4963c64bd2/leds.csv
```

It writes `ledmap.json` beside the positions file unless `--out` names
another path. Columns go around the tree's axis and rows go down from the
top, by the same height and angle that effects get. The middle column faces
where the capture started, and the seam is at the back. Each LED takes the
cell nearest its spot, and when two LEDs want one cell, the farther one takes
the nearest free cell. `ledmap` reports how many LEDs moved and how far. An
extrapolated LED gets no cell, so it stays dark.

The grid starts with cells about as far apart as neighboring LEDs, then gets
finer until every LED is within 1.5 cells of its spot. LEDs crowd on the side
the capture saw, so the grid comes out finer than their average spacing: the
first tree capture's 397 lit LEDs need 59×34 cells. `--width` and
`--height` set the grid instead, from 1 to 255 each.

To load the map, open WLED's file editor at `http://wled.local/edit`,
upload `ledmap.json`, and restart WLED. WLED reads the grid size from
`ledmap.json` only at boot, and the size turns on its 2D mode
(`deserializeMap` in WLED's `wled00/FX_fcn.cpp`). This hasn't been tried on
the tree yet.

## Develop

```sh
uv run pytest
uv run ruff format && uv run ruff check
uv run ty check
(cd server && just)
```

In `server/`, `just` formats, lints, and fails below 100% line coverage of
the library. `just mutants` runs mutation testing. Both need
[just](https://just.systems), [grcov](https://github.com/mozilla/grcov),
and [cargo-mutants](https://mutants.rs); the dev shell has them.

## Shape of it

1. **Pattern player (laptop, Python).** Loops a self-clocking gray-code
   pattern to WLED over DDP.
2. **Recorder (iPhone).** Records frames, ARKit poses, intrinsics, and depth.
   A dumb recorder; it doesn't control the LEDs. Stray Scanner, for now.
3. **Solver (laptop, Python, offline).** Decodes LED IDs, triangulates, cleans up with
   string and tree-shape priors, exports positions.
4. **Viewer and exporters.** A 3D preview, plus CSV/JSON, xLights model, and
   WLED ledmap outputs.
5. **Streamer (Rust server).** Computes 3D effects per LED and sends them
   to WLED over DDP.

## Context

- Why this exists and what already exists:
  [`../notes/mapping-existing-solutions.md`](../notes/mapping-existing-solutions.md)
- Why ARKit: [`../notes/mapping-arkit-approach.md`](../notes/mapping-arkit-approach.md)
- The target hardware: [`../notes/tree-setup.md`](../notes/tree-setup.md)

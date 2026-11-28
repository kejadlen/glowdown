# firmament

A mapping app for finding where each LED on a string is in 3D space, built
around an iPhone Pro (ARKit + LiDAR) and a WLED-driven string.

The name: a sky full of points of light, each with a coordinate.

## Status

The pattern player is built and checked on a single strand. The solver maps a
Stray Scanner recording, standing in for the iPhone recorder, and fits a cone
to a tree's LEDs. The streamer plays effect files from the solver's positions
file. Bundle adjustment, exporters, and a native recorder are design only. See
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

An effect is a Python file that defines `color(led, t)`. It gets one LED and
the time in seconds since the stream started, and returns `(r, g, b)` from 0
to 255; values outside that range are clamped.

```python
def color(led, t):
    return (255, 80, 0) if led.h < t % 1 else (0, 0, 0)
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

An extrapolated LED, marked in the positions file, is never lit: its
position is a guess past the end of the string, so `stream` sends black for
it whatever the effect returns. The ranges above span only the LEDs that
can light, so a long guess past the end doesn't squash the rest of the map.

The axis is the tree's, through the apex and the center of its base, when the
positions file has a fitted cone, and otherwise a vertical line through the
middle of the LEDs. Seen from above, `theta` increases clockwise.

Stream it to WLED, to a 3D preview in [Rerun](https://rerun.io)'s viewer, or
both, using a positions file in the [`leds.csv`](SPEC.md#led-positions)
format:

```sh
uv run firmament stream examples/rainbow.py --map leds.csv --host wled.local --preview
```

Leave out `--host` to only preview, or `--preview` to only light the LEDs.
The preview draws the LEDs the solver saw as gray dots, and each kind of
guess in its own color, flat when lit rather than shaded:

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

To look at a map on its own, without an effect running:

```sh
uv run firmament preview ../data/fb770bb311/leds.csv
```

It shows the same dots with the fitted cone, if the file has one. Hover
over a dot for its index; `--labels` draws every index on screen.

To see the map in motion, with the tree hiding its far side:

```sh
uv run firmament stream examples/cane.py --map leds.csv --preview --occlude
```

`examples/sweep.py` runs tilted planes through
the tree from five directions. An LED that's mapped wrong flashes out of
step with its neighbors as a plane passes it. `examples/cane.py` is a
rotating candy cane, whose diagonal stripes depend on each LED's angle
around the cone's axis, so a wrongly mapped angle breaks a stripe.
`examples/fireworks.py` bursts shells of light from points inside the
tree, so a wrongly mapped depth lights out of turn as a shell passes.
`examples/sun.py` circles a sun around the tree, lighting the side facing
it and leaving the far side in shadow. `examples/drift.py` is a lava lamp,
`examples/fire.py` sends flames up from the base, and `examples/fill.py`
pours wavy light down from the apex, froths, and draws it back up, or
fills from the base like water with `FROM_TOP = False`. All three sample
`noise` from `firmament.noise`, a smooth 3D field from 0 to 1, at each
LED's `nx`, `ny`, `nz`, so LEDs close in the room match however far
apart they are on the string. Any effect can import it.
`examples/fireflies.py` sends a few blinking glints wandering over the
tree's surface, and `examples/snow.py` drifts flakes down over it.
`examples/ripples.py` sends rings out from two drifting sources inside the
tree, which turn white where they cross. `examples/ring.py` turns a tilted
ring through the middle of the tree like a spun coin, around an axis that
wanders from upright. `examples/heart.py` projects a beating heart onto
the side facing where the capture started. At about
10 cm between LEDs, only a big shape with no thin parts reads; a star's
points fall between them. `examples/shuffle.py` plays the rest in a random
order, 30 s each, crossfading between them; edit its `PLAYLIST` to choose
which.
`stream` reloads the effect each time you save it. If a save fails to load
or raises an error, `stream` prints the error and keeps playing the last
version that worked. `--brightness` scales the colors sent to WLED, from 0 to
255 (default 64); the preview always shows full colors. `--fps` sets the
frame rate (default 30).

### From the Rust server

[`server/`](server/) is a port of `stream` to Rust, the start of a
long-running server. Its effects are [Fennel](https://fennel-lang.org)
files rather than Python. An effect file ends with its `color` function, or
a table holding it, and `color` returns red, green, and blue with `values`:

```fennel
(fn color [led t]
  (if (< led.h (% t 1)) (values 255 80 0) (values 0 0 0)))

{: color}
```

`led` has the same fields as in Python, plus `suspect` and `extrapolated`.
[`server/effects/rainbow.fnl`](server/effects/rainbow.fnl) is
`examples/rainbow.py` in Fennel, and sends the same frames:

```sh
cd server
cargo run --release -- stream effects/rainbow.fnl --map ../leds.csv --host wled.local --preview
```

The server reloads the effect when you save it, and falls back to the last
version that worked, as `stream` does. Its errors name the Fennel file and
line. `--preview`, `--occlude`, `--brightness`, and `--fps` work as they do
for `stream`. `--preview` starts the `rerun` command, so it needs Rerun's viewer
on your PATH; the dev shell has it, except on Intel Macs, where `cargo
install rerun-cli` does. `cargo build --no-default-features` leaves the
preview out, and builds much faster.

Each push to `main` that passes CI and changes `server/` publishes
binaries for macOS on Apple silicon and for Linux on x86-64 and ARM to
[GitHub Releases](https://github.com/kejadlen/glowdown/releases), tagged
`firmament-server-v<date>-<time>+<commit>`.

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
5. **Streamer (laptop, Python).** Computes 3D effects per LED and sends them
   to WLED over DDP.

## Context

- Why this exists and what already exists:
  [`../notes/mapping-existing-solutions.md`](../notes/mapping-existing-solutions.md)
- Why ARKit: [`../notes/mapping-arkit-approach.md`](../notes/mapping-arkit-approach.md)
- The target hardware: [`../notes/tree-setup.md`](../notes/tree-setup.md)

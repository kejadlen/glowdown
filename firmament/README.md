# firmament

A mapping app for finding where each LED on a string is in 3D space, built
around an iPhone Pro (ARKit + LiDAR) and a WLED-driven string.

The name: a sky full of points of light, each with a coordinate.

## Status

The pattern player is built and checked on a single strand. The solver maps a
Stray Scanner recording, standing in for the iPhone recorder, and fits a cone
to a tree's LEDs. The [Rust server](server/README.md) plays Fennel effect
files from the solver's positions file, and `firmament ledmap` exports it as
a WLED 2D ledmap. Bundle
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

## Check the map

The preview draws each LED in a color that shows how `solve` placed it:

| Group | Color | Position is |
| --- | --- | --- |
| `seen` | gray | placed from the recording |
| `interpolated` | purple | interpolated between placed LEDs, on the cone if there is one |
| `extrapolated` | orange | extended past either end of the string, on a straight line; never lit |
| `suspect` | red | placed, then dropped as too far from its neighbors, and interpolated |

To look at a map on its own, from this directory:

```sh
uv run firmament preview ../data/fb770bb311/leds.csv
```

The preview opens in [Rerun](https://rerun.io)'s viewer. Each group is
logged under `leds/<group>` and `sockets/<group>`, so you can hide it in the
viewer's blueprint panel. Hovering over a dot shows its index, and for a
placed LED its view count; `--labels` draws every index on screen. When the
file has a cone, the preview draws its surface as a green wireframe, so an
LED off the tree shows as off the tree.

A still map hides errors that motion shows. To play an effect over the map,
with the tree hiding its far side, from `server/`:

```sh
cargo run --release -- stream sweep --map ../leds.csv --preview --occlude
```

An LED that's mapped wrong flashes out of step with its neighbors as each
plane passes it. [Built-in effects](server/README.md#built-in-effects) lists
which effects catch which errors. To drop a bad placement, pass its index to
`solve --reject`.

## Play effects

[`firmament-server`](server/README.md) plays [Fennel](https://fennel-lang.org)
effects on the mapped LEDs, either from the command line or as a Home
Assistant light. Its README covers writing effects, the built-in effects,
Home Assistant, and Docker.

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

The last line runs the server's checks, which
[its README](server/README.md#develop) describes.

## Shape of it

Mapping runs in the following stages:

| Stage | Runs on | What it does |
| --- | --- | --- |
| Pattern player | laptop, Python | Loops a self-clocking ID pattern to WLED over DDP. |
| Recorder | iPhone | Records frames, poses, intrinsics, and depth, without controlling the LEDs. Stray Scanner, for now. |
| Solver | laptop, Python, offline | Decodes LED IDs, places each LED from depth, cleans up with string and cone priors, and writes positions. |
| Viewer and exporters | laptop, Python | Shows the map in 3D and exports a WLED ledmap. CSV, JSON, and xLights exporters are planned. |
| Streamer | Rust server | Computes 3D effects per LED and sends them to WLED over DDP. |

## Context

- Why this exists and what already exists:
  [`../notes/mapping-existing-solutions.md`](../notes/mapping-existing-solutions.md)
- Why ARKit: [`../notes/mapping-arkit-approach.md`](../notes/mapping-arkit-approach.md)
- The target hardware: [`../notes/tree-setup.md`](../notes/tree-setup.md)

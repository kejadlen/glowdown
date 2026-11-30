# glowdown

Notes and tools from LED fiddling.

## Current project

A slim Christmas tree (~7.5 ft tall, ~46" base diameter) wrapped in 500
WS2812B pixels (ten 5 m strings of 50), driven by WLED on a QuinLED Dig-Next-2.

The hardware build largely follows QuinLED's
[DIY addressable Christmas tree guide](https://quinled.info/2020/11/29/diy-addressable-christmas-tree-guide/).

The goal is to record each LED's 3D position, so effects can be computed from
where the lights *are* rather than where they sit on the wire. The plan is to
do the mapping with an iPhone Pro (ARKit + LiDAR) and a WLED-driven string.

## Map the LEDs

Mapping produces `leds.csv`: one row per LED with its position in meters (see
[`firmament/SPEC.md`](firmament/SPEC.md#led-positions)). You need Nix, WLED
on the network, and an iPhone Pro with
[Stray Scanner](https://github.com/strayrobots/scanner) installed. Run the
commands from `firmament/`, inside the repository's dev shell
(`nix develop ..`).

1. Play the ID pattern on the LEDs, and leave it running:

   ```sh
   uv run firmament play --host wled.local --leds 50
   ```

   Replace `wled.local` with your WLED's hostname or IP address, and `50` with
   the number of LEDs.
2. Record in Stray Scanner. Start with the phone facing the LEDs, because the
   map's axes come from where the recording starts: x to the right, y up, and z
   back toward you. Then walk slowly around the front of the LEDs for at least
   4.2 s, two cycles of the pattern. The room can stay lit, but keep bright
   windows and lamps out from behind the LEDs.
3. Press Ctrl-C to stop the player.
4. Copy the recording's folder from the phone into `data/`, which is ignored
   by version control.
5. Find the LED positions, with the same LED count you played:

   ```sh
   uv run firmament solve ../data/fb770bb311 --leds 50
   ```

   `solve` writes `leds.csv` into the recording's folder (`--out` changes
   this) and reports how many LEDs it placed. It drops a placement that sits
   more than 0.5 m from both its placed neighbors, fits a cone to the rest,
   and fills in each LED it couldn't identify along its strand, onto the cone
   when it's between two placed LEDs. Those get 0 in the `views` column. Set
   `--strand-length` if your strands aren't 50 LEDs long. On a single strand
   there's no cone to fit, and `solve` interpolates along straight lines.
6. Check the map by playing an effect in a 3D preview:

   ```sh
   cargo run --release --manifest-path server/Cargo.toml -- \
     stream server/effects/sweep.fnl --map ../data/fb770bb311/leds.csv --preview
   ```

The preview draws LEDs the solver didn't see in their own colors, so you can
tell guesses from placements at a glance. Red dots are placements the solver
dropped; to drop one it kept, list its index in a file and pass it with
`--reject`. To look at the map without an effect, run `firmament preview` on
the positions file. [Check the map](firmament/README.md#check-the-map) has
the details.

To play WLED's own 2D effects around the tree without the server, run
`uv run firmament ledmap ../data/fb770bb311/leds.csv`. Then upload the
`ledmap.json` it writes at `http://wled.local/edit` and restart WLED. See
[Load the map into WLED](firmament/README.md#load-the-map-into-wled).

## Layout

| Path | What's there |
| --- | --- |
| [`notes/tree-setup.md`](notes/tree-setup.md) | The tree: dimensions, string count, controller, power |
| [`notes/wled-and-control.md`](notes/wled-and-control.md) | WLED addressing, realtime streaming, ledmaps, controller options |
| [`notes/hardware-reference.md`](notes/hardware-reference.md) | Pixel chips, form factors, power rules of thumb |
| [`notes/mapping-existing-solutions.md`](notes/mapping-existing-solutions.md) | Survey of existing 3D LED mapping tools |
| [`notes/mapping-arkit-approach.md`](notes/mapping-arkit-approach.md) | Why and how to use ARKit for mapping |
| [`notes/porch-festoon.md`](notes/porch-festoon.md) | Separate project: a smart porch festoon (research stage) |
| [`firmament/`](firmament/) | The mapping app: pattern player, solver, and effect streamer |

## Status

- Research and notes: written (2026-11-14), compiled from a web research
  session plus earlier chats from October and November 2026.
- `firmament/`: mapped a single 50-LED strand in daylight (2026-11-22), and
  the tree's first 400 LEDs on 2026-11-27. On the tree, `solve` placed 223
  LEDs, dropped 9 of those as too far from their neighbors, fit a cone to
  the rest, and interpolated the other 177: 174 onto the cone, and 3 past
  the string's end on a straight line. `firmament ledmap` unwraps that map
  into a WLED 2D ledmap (2026-11-29), not yet loaded on the tree.
- Next steps (see [`firmament/DESIGN.md`](firmament/DESIGN.md#plan)): check
  whether WLED's numbering continues across the two 250-pixel outputs, then
  load the ledmap and do bundle adjustment.

## A note on provenance

Claims in `notes/` come from web research done in those sessions. Items marked
**(unverified)** were stated in an earlier session and not re-checked when
these notes were assembled. Treat them as leads, not facts.

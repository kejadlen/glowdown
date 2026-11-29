# WLED and control

How to drive and address the lights. Items from earlier sessions that weren't
re-checked are marked **(unverified)**.

## Addressing individual LEDs

- **Segments.** Split a string into ranges, down to a single LED, each with its
  own color, effect, and brightness. In Home Assistant each segment becomes its
  own light entity.
- **Pattern effects.** Grouping and spacing settings on a segment give repeats
  ("every other bulb", "two on, one off") without per-LED work.
- **JSON API.** Set the exact color of each LED by index in one request. Per-LED
  state is temporary; check how it interacts with saved presets before relying
  on it for scheduled looks.
- **Realtime streaming.** WLED can receive full frames over DDP or E1.31, for
  example from xLights, so an external program can compute every LED's color
  each frame. WLED returns to its own effect when the stream stops
  **(unverified)**, so the lights recover if the renderer dies.
- **Presets from Home Assistant.** Build looks as WLED presets and let Home
  Assistant switch between them (by date, for seasonal looks).

## Mapping inside WLED

- **2D mode plus an `ledmap`.** WLED can treat a string as a 2D grid with a
  `ledmap` file placing each LED in a cell, so built-in 2D effects play across
  the real layout. The default map is `ledmap.json`, and others are
  `ledmap1.json` and up. Only `ledmap.json` can set the grid's `width` and
  `height`, each up to 255, and only at boot. `map` lists the cells row by
  row, each holding the physical LED drawn there or -1 for a gap. WLED's
  mapping docs describe the array the other way around, but the code
  (`deserializeMap` in `wled00/FX_fcn.cpp`) reads it as cells. Checked
  against the source on 2026-11-29.
- [led_camera_map](https://github.com/savdb/led_camera_map) generates a ledmap
  from a webcam and uploads it to WLED. The author developed it on the
  MoonModules fork of WLED for its better 2D support **(unverified)**.
- Limits: positions snap to a grid, and it's 2D only.
- Cheap trick from the WLED forum: a ledmap that orders pixels by **height
  only** already works well for most regular effects on a tree
  ([thread](https://wled.discourse.group/t/2d-effects-on-a-christmas-tree/10416)).

## xLights

xLights runs on a computer and sends data to WLED; set the output protocol to
DDP. See [Adafruit's guide](https://learn.adafruit.com/xlights-for-sparkle-motion-board/xlights-setup-and-mapping).
If xLights sits in the stack, a 3D custom model of the tree gives a ready-made
effects engine. xLights plus Falcon Player (FPP, on a Raspberry Pi) is the
usual next step for sequenced shows, and FPP can drive WLED over E1.31 or DDP
**(unverified)**.

## Controller options (earlier session, **unverified**)

The WLED firmware decides chip support, so any of these drive the same lights.
The differences are build quality, protection, and polish.

| Option | Notes |
| --- | --- |
| QuinLED Dig-Uno / Dig-Quad / Dig-Next-2 | Community favorite: level shifters, fused outputs, screw terminals. Bare board needs an enclosure. Mostly sold from the EU. |
| Athom | Pre-assembled, pre-flashed. Less protection (fusing); some models are older ESP8266. |
| Gledopto | ESP32 in a finished enclosure. Fewer config options. |
| ABC WLED controllers | ESP32 boards for 5/12/24V, optional Ethernet. German shop. |
| DIY ESP32 | Cheapest; you handle level shifting and fusing yourself. |

For anything permanent, wired Ethernet is worth having.

## Flashing the Dig-Next-2

Researched 2026-11-21. The board ships with WLED already installed, so
flashing is only needed to update, reset, or switch software.

1. Plug the Dig-Next-2 into your computer with a data-capable USB-C cable.
2. In a Chrome-based browser (Web Serial), open
   [install.quinled.info/dig-next-2/](https://install.quinled.info/dig-next-2/).
3. Pick the board version from the dropdown, hit "Install", and choose the
   "USB Serial" port. It takes about 3 minutes.
4. Join the board's WLED-AP Wi-Fi (default password `wled1234`) from a phone or
   computer and add the 2.4GHz home network.

Notes:

- **Use QuinLED's build.** It has the multi-relay usermod compiled in and
  configured; without it the Dig-Next-2 produces no output power
  ([guide](https://quinled.info/dig-next-2-multi-relay-guide/)). Don't use a
  generic WLED binary.
- **Flashing resets settings.** Reapply the LED config afterwards (WS2812B, GRB,
  two outputs of 250, current limit), or back up the config first.
- **USB-C is for standby power and flashing only**, not for driving LEDs
  ([FAQ](https://dig-next.info/dig-next-2-faq.html)). Flashing with the LED
  supply disconnected is a precaution of ours, not from the installer page.
- **OTA alternative:** Settings, then Security & Updates, then Manual OTA
  Update, using QuinLED's pre-compiled `.bin` from the
  [QuinLED-Firmware repo](https://github.com/intermittech/QuinLED-Firmware/releases)
  (it has a Dig-Next-2 folder). A forum user warned that OTA to WLED 16.x on
  older QuinLED ESP32s needed physical access to recover; that report was about
  earlier boards, not the Dig-Next-2, but keep USB access handy
  ([thread](https://wled.discourse.group/t/16-x-problems-with-early-quinled-esp32s/15450)).
- Other software (ESPHome, FastLED): see the
  [pinout guide](https://quinled.info/dig-next-2-pinout-guide/).

## Sound reactivity (Dig-Next-2)

Researched 2026-11-21; not yet tested on the board.

The Dig-Next-2 has a built-in I2S PDM microphone, with a hole in the case for it.
QuinLED's compiled WLED has it pre-configured
([mic page](https://quinled.info/dig-next-2-microphone/)).

1. Check Config → Usermods for **AudioReactive**. If it's missing, the firmware
   was built without the usermod; reflash with QuinLED's installer. Don't change
   the mic type or pins on the QuinLED build.
2. Pick an effect with a **music note icon** (for example Gravimeter).
3. Tune in the AudioReactive settings, in this order
   ([WLED docs](https://kno.wled.ge/advanced/audio-reactive/)):
   - **Squelch** first: raise until the lights stop reacting to room noise
     (older docs give a default of 10, with 4-20 typical).
   - **Gain:** the perceived input volume (default 60).
   - **AGC:** start with Normal.

Notes:

- Keep the mic hole unobstructed.
- Sound reactivity only applies to WLED's own effects. If an external renderer
  streams frames over DDP (see `../firmament/`), WLED's audio effects aren't
  running.
- Audio sync lets other WLED devices use one device's microphone.

## Alternative: Pixelblaze

A commercial controller built around mapped, code-driven patterns. MariMapper
can export maps for it. It's arguably the most polished option for spatial
effects, but it replaces WLED, and Home Assistant integration goes through
community projects.

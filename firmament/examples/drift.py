"""Lava lamp: soft blobs of color drift and merge through the tree.

Two noise fields drift past each other through the tree's volume, and where their average
runs high, an LED glows. Because the field is over space, a blob is a cluster of LEDs that
are close in the room, whichever strands they're on, and an LED mapped to the wrong place
lights apart from the blob it should belong to.
"""

import colorsys

from firmament.noise import noise

SCALE = 2.0  # Noise features per unit; the map's largest span is 2.
DRIFT = ((0.04, 0.10, 0.02), (-0.03, -0.06, 0.05))  # Each field's motion, in units a second.
THRESHOLD = 0.58  # Where a blob's edge falls in the field; about a third of the tree glows.
SOFTNESS = 0.08  # How wide that edge is.
HUE = 0.02  # The blobs' hue at the start, 0 to 1: orange.
HUE_RANGE = 0.12  # How far the hue strays from one blob to another.
HUE_CYCLE_SECONDS = 90.0  # One trip of the base hue around the color wheel.
BACKGROUND = (18, 0, 36)


def _smoothstep(lo, hi, x):
    t = min(1.0, max(0.0, (x - lo) / (hi - lo)))
    return t * t * (3 - 2 * t)


def color(led, t):
    fields = [
        noise(
            led.nx * SCALE + dx * t,
            led.ny * SCALE + dy * t,
            led.nz * SCALE + dz * t,
            octaves=2,
            seed=7 * i,
        )
        for i, (dx, dy, dz) in enumerate(DRIFT)
    ]
    # Averaging narrows the spread, so stretch it back around the middle.
    v = 0.5 + (sum(fields) / len(fields) - 0.5) * 2.5
    glow = _smoothstep(THRESHOLD - SOFTNESS, THRESHOLD + SOFTNESS, v)
    hue = (HUE + HUE_RANGE * (fields[0] - 0.5) * 2 + t / HUE_CYCLE_SECONDS) % 1.0
    blob = [255 * c for c in colorsys.hsv_to_rgb(hue, 1.0, 1.0)]
    return tuple(b + (c - b) * glow for b, c in zip(BACKGROUND, blob, strict=True))

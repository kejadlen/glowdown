"""Ripples: two drifting sources inside the tree send out rings that cross and interfere.

Each source sends spherical crests out through the LEDs in its own color, fading with
distance. Where crests from both cross, the colors add toward white, and as the sources
drift those crossings slide through the tree in shifting moiré. Distances use the normalized
coordinates, which keep the map's proportions, so a ring stays round however the tree is
shaped, and an LED at the wrong depth sits off its ring.
"""

import functools
import math

from firmament.noise import noise

WAVELENGTH = 0.9  # The distance between crests; the map's largest span is 2.
FREQUENCY = 0.25  # Crests a second leaving each source.
# Higher makes the crests thinner. At 8 a crest is a couple of LEDs thick, so it glides
# through them rather than flickering between them, and holds each for about a second.
SHARPNESS = 8
FADE = 1.4  # A crest this far from its source is a third as bright.
WANDER = 0.1  # How quickly the sources drift, in noise units a second.
REACH = (0.2, 0.6)  # How far a source strays from the middle, across and up.
SOURCES = ((0, 180, 255), (255, 40, 160))  # Each source's color.
BACKGROUND = (2, 0, 6)


@functools.lru_cache(maxsize=4)
def sources(t):
    """Each source's position at time `t`, in normalized coordinates."""
    across, up = REACH

    def stray(seed, reach):
        return reach * max(-1.0, min(1.0, (noise(WANDER * t, 0.0, 0.0, seed=seed) - 0.5) * 3))

    return tuple(
        (stray(10 * k, across), stray(10 * k + 1, up), stray(10 * k + 2, across))
        for k in range(len(SOURCES))
    )


def crest(d, t):
    """How near a crest is to distance `d` from a source at time `t`: 1 on it, 0 between."""
    phase = d / WAVELENGTH - FREQUENCY * t
    return ((math.cos(2 * math.pi * phase) + 1) / 2) ** SHARPNESS * math.exp(-d / FADE)


def color(led, t):
    rgb = list(BACKGROUND)
    for source, tint in zip(sources(t), SOURCES, strict=True):
        c = crest(math.dist((led.nx, led.ny, led.nz), source), t)
        for i in range(3):
            rgb[i] += tint[i] * c
    return tuple(min(255, c) for c in rgb)

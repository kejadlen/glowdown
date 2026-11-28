"""Heart: a heart projected onto the front of the tree, beating.

The front is the side facing where the capture started. Each LED facing that way is placed
on a flat picture by its `nx` and `ny`, as seen from there, and lights red if it falls
inside the heart. With LEDs about a tenth of the map apart, only a big shape with no thin
parts reads, so the heart fills most of the tree's wide lower half, and each beat swells it
and brightens it.
"""

import math

CENTER = (0.0, -0.3)  # The heart's center in nx and ny; low, where the tree is wide.
SIZE = 0.27  # The heart's lobes reach about 1.2 times this from the center.
FACING = 0.2  # An LED lights only if it faces the front at least this squarely.
BEAT_SECONDS = 1.1  # One lub-dub.
SWELL = 0.12  # How much bigger the heart gets on the lub.
THUMP = 0.05  # How long each thump lasts, as a share of a beat.
DUB = (0.25, 0.6)  # When the second thump lands, as a share of a beat, and how strong it is.
HEART = (255, 10, 40)
REST = 0.5  # The heart's brightness between beats.
BACKGROUND = (5, 0, 4)


def pulse(t):
    """How hard the heart is beating, 0 at rest to about 1 on the lub."""
    p = t / BEAT_SECONDS % 1.0
    at, strength = DUB
    return math.exp(-((p / THUMP) ** 2)) + strength * math.exp(-(((p - at) / THUMP) ** 2))


def inside(u, w, size):
    """Whether (u, w) in nx and ny falls inside a heart `size` big around CENTER."""
    cx, cy = CENTER
    x, y = (u - cx) / size, (w - cy) / size
    return (x * x + y * y - 1) ** 3 - x * x * y**3 <= 0


def color(led, t):
    if math.cos(led.theta) < FACING:
        return BACKGROUND
    beat = pulse(t)
    if not inside(led.nx, led.ny, SIZE * (1 + SWELL * beat)):
        return BACKGROUND
    brightness = REST + (1 - REST) * min(1.0, beat)
    return tuple(c * brightness for c in HEART)

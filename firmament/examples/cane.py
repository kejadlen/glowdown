"""Rotating candy cane: diagonal red and white stripes spiral up the tree and turn.

A stripe follows `theta` around the axis plus a climb with height, so the bands wrap the
tree diagonally the way a candy cane's do, and the whole pattern turns by shifting that
phase with time. It leans on the cone's axis: an LED whose angle is mapped wrong sits on the
wrong stripe, and breaks the diagonal it should continue.
"""

import math

STRIPES = (
    4  # Red bands around the tree; the white ones fall between them. Even, so the pattern closes.
)
TWIST = 1.0  # How far each band climbs, in turns around the axis, over the tree's height.
REVOLUTIONS_PER_SECOND = 0.08  # One turn every 12.5 s.
RED = (230, 30, 40)
WHITE = (245, 240, 230)


def color(led, t):
    phase = led.theta / (2 * math.pi) + TWIST * led.h - t * REVOLUTIONS_PER_SECOND
    # Snap to the nearest stripe edge before flooring: a whole-number TWIST puts the top of
    # the tree exactly on a seam, and float error there would flip it to the next stripe.
    return RED if math.floor(phase * STRIPES + 1e-9) % 2 == 0 else WHITE

"""Rotating candy cane: diagonal red and white stripes spiral up the tree and turn.

A stripe follows `theta` around the axis plus a climb with height, so the bands wrap the
tree diagonally the way a candy cane's do, and the whole pattern turns by shifting that
phase with time. It leans on the cone's axis: an LED whose angle is mapped wrong sits on the
wrong stripe, and breaks the diagonal it should continue.
"""

import math

STRIPES = 4  # Red bands around the tree. Even, so the pattern closes on itself going round.
TWIST = 1.0  # How far each band climbs, in turns around the axis, over the tree's height.
RED_SHARE = 0.35  # Of each red-and-white period, the share that's red. A cane's white is wider.
REVOLUTIONS_PER_SECOND = 0.08  # One turn every 12.5 s.
RED = (255, 24, 32)
WHITE = (255, 255, 255)


def color(led, t):
    phase = led.theta / (2 * math.pi) + TWIST * led.h - t * REVOLUTIONS_PER_SECOND
    # Position within one red-and-white period, 0 to 1, snapped to the nearest edge first: a
    # whole-number TWIST puts the top of the tree exactly on a seam, where float error would
    # otherwise flip it into the next stripe.
    within = (phase * (STRIPES / 2) + 1e-9) % 1.0
    return RED if within < RED_SHARE else WHITE

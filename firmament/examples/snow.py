"""Snow: flakes drift down over the tree, swaying as they fall.

Each flake is an angle around the axis and a height, falling from above the tree to below it
and swaying from side to side, then starting over somewhere new. As with the fireflies, an
LED is measured against a flake at the LED's own distance from the axis, so flakes fall over
the tree's surface, and one LED lighting out of turn in a falling column shows a bad height.
"""

import functools
import math
import random

COUNT = 20
GLOW = 0.06  # The radius of a flake's glow, about an LED's spacing; the map's largest span is 2.
FALL = (5.0, 8.0)  # The fastest and slowest a flake falls the tree's height, in seconds.
SWAY = 0.35  # How far a flake sways around the axis, in radians.
SWAY_SECONDS = (2.0, 3.5)  # The shortest and longest sway back and forth.
TOP, BOTTOM = 1.1, -1.1  # Where a flake starts and ends in ny, just past the tree.
FLAKE = (200, 220, 255)
NIGHT = (0, 2, 10)


@functools.lru_cache(maxsize=COUNT)
def _flake(i):
    """Flake `i`'s fall time, sway period, and where in its fall it starts."""
    rng = random.Random(i)
    return rng.uniform(*FALL), rng.uniform(*SWAY_SECONDS), rng.random()


@functools.lru_cache(maxsize=COUNT * 2)
def _position(i, t):
    """Flake `i`'s angle around the axis and height in ny."""
    fall, sway, start = _flake(i)
    falls, along = divmod(t / fall + start, 1.0)
    # Each fall starts at a new angle, the same one every time that fall comes around.
    theta = random.Random(f"{i}/{int(falls)}").uniform(-math.pi, math.pi)
    theta += SWAY * math.sin(2 * math.pi * t / sway)
    return theta, TOP + (BOTTOM - TOP) * along


def _glow(led, theta, ny):
    if abs(led.ny - ny) > 3 * GLOW:
        return 0.0
    rho = math.hypot(led.nx, led.nz)
    # The chord between the LED and the flake's angle, at the LED's distance from the axis.
    chord = 2 * rho * math.sin((led.theta - theta) / 2)
    return math.exp(-(chord * chord + (led.ny - ny) ** 2) / (GLOW * GLOW))


def color(led, t):
    total = min(1.0, sum(_glow(led, *_position(i, t)) for i in range(COUNT)))
    return tuple(n + (f - n) * total for f, n in zip(FLAKE, NIGHT, strict=True))

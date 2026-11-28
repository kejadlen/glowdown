"""Fireflies: a few glints wander over the tree, each blinking on and off at its own pace.

A firefly is an angle around the axis and a height, wandering along a smooth noise path. An
LED is measured against it at the LED's own distance from the axis, so the firefly hugs the
tree's surface wherever the LEDs are, and an LED with a wrongly mapped angle or height
glints out of line with its neighbors. While lit, a firefly leaves a short fading trail.
"""

import functools
import math
import random

from firmament.noise import noise

COUNT = 10
# The radius of a firefly's glow; the map's largest span is 2. About an LED's spacing, so a
# firefly is a glint of one or two LEDs that winks out as it passes between them.
GLOW = 0.06
WANDER = 0.25  # How quickly a firefly's path changes direction, in noise units a second.
SWAY = 2.5  # How far a firefly strays around the axis from its steady drift, in radians.
DRIFT = 0.35  # The fastest steady drift around the axis, in radians a second.
HEIGHT = 0.85  # Fireflies stay between -HEIGHT and HEIGHT in ny.
BLINK = (2.5, 4.5)  # The shortest and longest blink cycle, in seconds.
TRAIL = 2  # Past positions in a trail.
TRAIL_STEP = 0.08  # Seconds between them.
TRAIL_FADE = 0.45  # Each step back is this much as bright as the one after it.
COLOR = (170, 255, 30)
DUSK = (0, 3, 6)


@functools.lru_cache(maxsize=COUNT)
def _firefly(i):
    """Firefly `i`'s fixed traits: where it starts, how it drifts, and how it blinks."""
    rng = random.Random(i)
    return (
        rng.uniform(-math.pi, math.pi),
        rng.uniform(-DRIFT, DRIFT),
        rng.uniform(*BLINK),
        rng.random(),
    )


@functools.lru_cache(maxsize=COUNT * (TRAIL + 1) * 2)
def _position(i, t):
    """Firefly `i`'s angle around the axis, its height in ny, and how brightly it's lit."""
    start, drift, period, phase = _firefly(i)
    sway = noise(WANDER * t, 10.0 * i, 0.0, seed=21)
    rise = noise(WANDER * t, 10.0 * i, 0.0, seed=22)
    theta = start + drift * t + SWAY * (sway - 0.5) * 2
    ny = HEIGHT * max(-1.0, min(1.0, (rise - 0.5) * 3))
    # Lit for the first part of each blink cycle, swelling and fading smoothly.
    lit = max(0.0, math.sin(2 * math.pi * (t / period + phase))) ** 2
    return theta, ny, lit


def _glow(led, theta, ny):
    rho = math.hypot(led.nx, led.nz)
    # The chord between the LED and the firefly's angle, at the LED's distance from the axis.
    chord = 2 * rho * math.sin((led.theta - theta) / 2)
    return math.exp(-(chord * chord + (led.ny - ny) ** 2) / (GLOW * GLOW))


def color(led, t):
    total = 0.0
    for i in range(COUNT):
        weight = 1.0
        for step in range(TRAIL + 1):
            # Round the trail's times so every LED in a frame shares the cached positions.
            theta, ny, lit = _position(i, round(t - step * TRAIL_STEP, 6))
            total += weight * lit * _glow(led, theta, ny)
            weight *= TRAIL_FADE
    total = min(1.0, total)
    return tuple(d + (c - d) * total for c, d in zip(COLOR, DUSK, strict=True))

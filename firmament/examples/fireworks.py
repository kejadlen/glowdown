"""Fireworks: shells of light burst from points inside the tree and fade, a few at a time.

Each burst picks a seeded point inside the tree, flashes white there, and sends a spherical
shell out through the LEDs that slows, crackles, and fades. Distances use the normalized
coordinates, which keep the map's proportions, so a shell stays round however the tree is
shaped, and an LED mapped too deep or too shallow lights out of turn as the shell passes.
"""

import functools
import math
import random

INTERVAL = 0.8  # Seconds between bursts.
LIFE = 2.4  # Seconds a burst lasts, so three are in the air at once.
REACH = 0.8  # The shell's final radius; the map's largest span is 2.
WIDTH = 0.09  # The shell's thickness, as the width of its falloff.
FLASH = 0.15  # Seconds the white flash at the center lasts.
FLASH_WIDTH = 0.12
CRACKLE = 0.45  # Share of a burst's life after which its shell twinkles.
TWINKLES_PER_SECOND = 15
REST = (3, 2, 6)  # Unlit LEDs, faintly visible so the tree's shape stays.
COLORS = (
    (255, 170, 40),
    (255, 40, 40),
    (40, 255, 90),
    (60, 120, 255),
    (255, 60, 200),
    (200, 220, 255),
)

ALIVE = math.ceil(LIFE / INTERVAL)


@functools.lru_cache(maxsize=2 * ALIVE)
def _burst(k):
    """Burst `k`'s center and color, the same every time it's asked for."""
    rng = random.Random(k)
    y = rng.uniform(-0.5, 0.5)
    # The tree narrows toward the top, so a higher burst stays closer to the axis.
    spread = 0.3 * (1 - y) / 2
    rho, phi = spread * math.sqrt(rng.random()), rng.uniform(0, 2 * math.pi)
    return (rho * math.sin(phi), y, rho * math.cos(phi)), rng.choice(COLORS)


def _radius(age):
    """The shell bursts out fast and slows, like a real shell's stars."""
    return REACH * (1 - (1 - age / LIFE) ** 3)


def _glow(led, k, age):
    """How brightly burst `k`'s shell and flash light `led`, `age` seconds after it bursts."""
    if not 0 <= age < LIFE:
        return 0.0, 0.0
    (cx, cy, cz), _ = _burst(k)
    d = math.dist((led.nx, led.ny, led.nz), (cx, cy, cz))
    p = age / LIFE
    shell = math.exp(-(((d - _radius(age)) / WIDTH) ** 2)) * (1 - p) ** 2
    if p > CRACKLE and _noise(led.index, k, int(age * TWINKLES_PER_SECOND)) < 0.5:
        shell *= 0.15
    flash = math.exp(-((d / FLASH_WIDTH) ** 2)) * max(0.0, 1 - age / FLASH)
    return shell, flash


def _noise(*ints):
    # A tuple of ints hashes the same on every run, unlike a string, so the crackle repeats.
    return hash(ints) % 1009 / 1009


def color(led, t):
    newest = math.floor(t / INTERVAL)
    rgb = list(REST)
    for k in range(newest - ALIVE + 1, newest + 1):
        shell, flash = _glow(led, k, t - k * INTERVAL)
        _, burst = _burst(k)
        for c in range(3):
            rgb[c] += burst[c] * shell + 255 * flash
    return tuple(min(255, c) for c in rgb)

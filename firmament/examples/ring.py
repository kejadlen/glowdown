"""Ring: a tilted ring of light around the middle of the tree, turning like a spun coin.

The ring is where a plane through the middle of the map cuts the tree. The plane leans TILT
from square to an axis, and the direction it leans circles that axis, so the ring's high
side runs round it. The axis itself drifts, wandering up to REACH from upright, so the ring
never settles into one wobble. Distances use the normalized coordinates, which keep the
map's proportions, so the ring stays flat however the tree is shaped. With LEDs about 10 cm
apart, a thinner ring breaks into dashes, and a hard edge pops LEDs on and off as it turns,
so brightness fades smoothly away from the plane.
"""

import functools
import math

from firmament.noise import noise

SECONDS_PER_TURN = 6.0
TILT = math.radians(30)
REACH = math.radians(45)  # How far the axis can lean from upright.
WANDER = 0.05  # How quickly the axis drifts, in noise units a second.
# How far from the plane an LED is still a third lit; the map's largest span is 2, so about
# 8 cm on the tree. Thinner than this, gaps of two or three LEDs open along the front.
WIDTH = 0.08
RING = (255, 170, 40)
BACKGROUND = (4, 2, 12)


def axis(t):
    """The axis the ring turns around at time `t`, as a unit vector in nx, ny, nz."""

    def stray(seed):
        # Scaled so the axis seldom reaches REACH; any more and it sits there half the time.
        return max(-1.0, min(1.0, (noise(WANDER * t, 0.0, 0.0, seed=seed) - 0.5) * 1.5))

    # Each horizontal part reaching tan(REACH) keeps the axis within REACH of upright along x
    # and z, and a little past it on the diagonals.
    x, z = (math.tan(REACH) * stray(seed) for seed in (0, 1))
    length = math.sqrt(x * x + 1 + z * z)
    return (x / length, 1 / length, z / length)


def _upright_to(a, v):
    """`v` turned by the smallest rotation that takes upright, (0, 1, 0), to the unit vector `a`."""
    ax, ay, az = a
    vx, vy, vz = v
    # Rodrigues' formula with k = up × a = (az, 0, -ax) and cos = ay. Turning the same fixed
    # basis by the smallest rotation keeps the ring's lean from jumping as the axis drifts.
    kv = az * vx - ax * vz
    cross = (ax * vy, -ax * vx - az * vz, az * vy)
    return tuple(
        vi * ay + ci + ki * kv / (1 + ay)
        for vi, ci, ki in zip(v, cross, (az, 0.0, -ax), strict=True)
    )


@functools.lru_cache(maxsize=4)
def normal(t):
    """The ring's plane at time `t`, as a unit vector in nx, ny, nz."""
    lean = 2 * math.pi * t / SECONDS_PER_TURN
    upright = (
        math.sin(TILT) * math.sin(lean),
        math.cos(TILT),
        math.sin(TILT) * math.cos(lean),
    )
    return _upright_to(axis(t), upright)


def color(led, t):
    a, b, c = normal(t)
    d = a * led.nx + b * led.ny + c * led.nz
    glow = math.exp(-((d / WIDTH) ** 2))
    return tuple(bg + (ring - bg) * glow for ring, bg in zip(RING, BACKGROUND, strict=True))

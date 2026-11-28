"""A sun circles the tree, lighting the side that faces it and leaving the far side in shadow.

Each LED is shaded by how squarely the tree's surface there faces the sun: the dot product of
the surface's outward normal, found from `theta`, and the sun's direction. The lit half turns
with the sun, so the tree reads as a solid, and an LED whose angle is mapped wrong lights on
the shadow side or sits dark in the sun.
"""

import math

SECONDS_PER_ORBIT = 12.0
ELEVATION = math.radians(25)  # The sun's height above the horizon.
SLOPE = math.radians(15)  # How far the tree's surface faces up; a cone's sides lean in.
DAY = (255, 170, 60)
NIGHT = (6, 8, 30)


def facing(led, t):
    """The cosine between the surface normal at `led` and the sun, -1 to 1."""
    sun = 2 * math.pi * t / SECONDS_PER_ORBIT
    # Both directions point out at an angle around the axis, tilted up; their dot product
    # reduces to this.
    return math.cos(SLOPE) * math.cos(ELEVATION) * math.cos(led.theta - sun) + math.sin(
        SLOPE
    ) * math.sin(ELEVATION)


def color(led, t):
    lit = max(0.0, facing(led, t))
    return tuple(n + (d - n) * lit for d, n in zip(DAY, NIGHT, strict=True))

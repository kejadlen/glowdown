"""Star: a five-pointed star projected onto the front of the tree, spinning slowly in place.

The front is the side facing where the capture started. Each LED facing that way is placed
on a flat picture by its `nx` and `ny`, as seen from there, and lights gold if it falls
inside the star's outline, with a sheen sweeping across it now and then. It's a check on the
map as much as an effect: from the start view, a good map draws a crisp star, and a bad one
smudges its edges and points.
"""

import functools
import math

CENTER = (0.0, -0.25)  # The star's center in nx and ny; low, where the tree is wide.
OUTER, INNER = 0.36, 0.15  # The radius of its points and of the notches between them.
POINTS = 5
FACING = 0.2  # An LED lights only if it faces the front at least this squarely.
EDGE = 0.03  # How soft the star's outline is.
SPIN_SECONDS = 40.0  # One full turn.
SHEEN_SECONDS = 5.0  # How often the sheen sweeps across.
SHEEN_WIDTH = 0.08
STAR = (255, 170, 20)
SHEEN = (255, 255, 200)
SKY = (0, 5, 22)


@functools.lru_cache(maxsize=2)
def outline(t):
    """The star's corners at time `t`, alternating point and notch, in nx and ny."""
    cx, cy = CENTER
    turn = 2 * math.pi * t / SPIN_SECONDS
    corners = []
    for k in range(2 * POINTS):
        radius = OUTER if k % 2 == 0 else INNER
        # The first point is straight up.
        angle = math.pi / 2 + turn + math.pi * k / POINTS
        corners.append((cx + radius * math.cos(angle), cy + radius * math.sin(angle)))
    return tuple(corners)


def distance(u, w, t):
    """How far (u, w) is from the star's outline: negative inside, positive outside."""
    corners = outline(t)
    nearest, inside = math.inf, False
    for (ax, ay), (bx, by) in zip(corners, corners[1:] + corners[:1], strict=True):
        # The nearest point on this edge, clamped to the edge's ends.
        dx, dy = bx - ax, by - ay
        s = max(0.0, min(1.0, ((u - ax) * dx + (w - ay) * dy) / (dx * dx + dy * dy)))
        nearest = min(nearest, math.hypot(u - ax - s * dx, w - ay - s * dy))
        # A ray to the right crosses the outline an odd number of times from inside.
        if (ay > w) != (by > w) and u < ax + (w - ay) * dx / dy:
            inside = not inside
    return -nearest if inside else nearest


def color(led, t):
    if math.cos(led.theta) < FACING:
        return SKY
    d = distance(led.nx, led.ny, t)
    fill = min(1.0, max(0.0, 0.5 - d / (2 * EDGE)))
    if fill == 0.0:
        return SKY
    # A band sweeping up and to the right across the star, once every SHEEN_SECONDS.
    cx, cy = CENTER
    sweep = (t / SHEEN_SECONDS % 1.0) * 4 * OUTER - 2 * OUTER
    across = ((led.nx - cx) + (led.ny - cy)) / math.sqrt(2)
    sheen = math.exp(-(((across - sweep) / SHEEN_WIDTH) ** 2))
    star = tuple(s + (h - s) * sheen for s, h in zip(STAR, SHEEN, strict=True))
    return tuple(k + (s - k) * fill for s, k in zip(star, SKY, strict=True))

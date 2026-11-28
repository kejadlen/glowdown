"""Filling up: light pours down the tree from the apex, froths at the base, then recedes.

The light's edge is a surface through the tree, rocked by a slosh and roughened by waves
from a noise field that drifts across it, so the waterline rolls unevenly around the tree
and the foam swells on the crests. It holds a moment at the far end while the foam froths.
Behind it, LEDs shimmer from bright near the edge to deep blue far from it, so a misplaced
LED sits lit past the line or dark short of it. Set FROM_TOP to False to fill from the base
like water.
"""

import math

from firmament.noise import noise

FROM_TOP = True  # Pour down from the apex; False fills up from the base.
FILL, FULL, DRAIN, EMPTY = 6.0, 2.0, 3.5, 1.0  # Seconds in each part of a cycle.
SLOSH = 0.05  # How far the surface tilts, as a share of the tree's height per unit across.
SLOSH_SECONDS = 1.7  # One rock back and forth.
TURN_SECONDS = 11.0  # The direction of the slosh goes once around the axis.
WAVES = 0.09  # How far a crest or trough strays from the surface, as a share of the height.
WAVE_SCALE = 2.5  # Waves per unit across; the map's largest span is 2.
WAVE_DRIFT = (0.25, 0.15)  # How fast the waves move across the surface, in units a second.
CHURN = 0.6  # How fast the waves change shape as they drift.
FOAM = 0.05  # The width of the foam band at the surface, as a share of the tree's height.
CREST_FOAM = 1.0  # How much wider the foam gets at the top of a crest.
FROTH = 1.0  # While full, how much wider the foam swells where it froths up.
FROTH_SCALE = 5.0  # Froth patches per unit; finer than the waves.
FROTH_SPEED = 2.5  # How fast the froth boils, in units of its field a second.
FROTH_RAMP = 0.4  # Seconds the froth takes to build at the start of the hold and settle at the end.
SHIMMER = 0.35  # How much the water's brightness ripples, as a share of its color.
SHIMMER_SCALE = 3.0
# The water stays well below the foam's brightness, so the waterline stands out from it.
SHALLOW = (0, 60, 190)
DEEP = (0, 15, 70)
DEPTH = 0.6  # Water this deep, as a share of the tree's height, is at its darkest.
FOAM_COLOR = (255, 255, 255)
AIR = (2, 2, 6)

CYCLE = FILL + FULL + DRAIN + EMPTY
# Empty, the surface clears the tree, for a dark beat between cycles. Full, it holds at the
# far end, so the tree is never all water with no waterline to watch.
LOW = -(SLOSH + WAVES + 2 * FOAM * (1 + CREST_FOAM))
HIGH = 1.0


def level(t):
    """How far the surface has come along the axis, as a share of the tree's height.

    It slows into the hold at the far end and pulls away gently, where the waterline is still
    on the tree, and moves quickly through the empty end, where nothing shows.
    """
    s = t % CYCLE
    if s < FILL:
        share = math.sin(math.pi / 2 * s / FILL)
    elif s < FILL + FULL:
        share = 1.0
    elif s < FILL + FULL + DRAIN:
        share = math.cos(math.pi / 2 * (s - FILL - FULL) / DRAIN)
    else:
        share = 0.0
    return LOW + (HIGH - LOW) * share


def froth(t):
    """How hard the foam froths, 0 outside the hold to 1 through the middle of it."""
    s = t % CYCLE - FILL
    if not 0 < s < FULL:
        return 0.0
    x = min(1.0, s / FROTH_RAMP, (FULL - s) / FROTH_RAMP)
    return x * x * (3 - 2 * x)


def wave(led, t):
    """How far the waves lift the surface over `led`, -1 at a trough to 1 at a crest.

    The waves vary across the surface but not along the axis, so every LED in a column
    sees the same crest, and the waterline rolls around the tree as they drift.
    """
    dx, dz = WAVE_DRIFT
    v = noise(led.nx * WAVE_SCALE + dx * t, led.nz * WAVE_SCALE + dz * t, CHURN * t, octaves=2)
    # Two octaves bunch the noise around its middle, so stretch it back out to -1 to 1.
    return max(-1.0, min(1.0, (v - 0.5) * 4))


def depth(led, t, crest=None):
    """How far `led` is behind the surface, as a share of the tree's height; negative is past it.

    `crest` is `wave(led, t)`, for a caller that has it already.
    """
    if crest is None:
        crest = wave(led, t)
    tilt = SLOSH * math.sin(2 * math.pi * t / SLOSH_SECONDS)
    turn = 2 * math.pi * t / TURN_SECONDS
    surface = level(t) + tilt * (led.nx * math.cos(turn) + led.nz * math.sin(turn))
    return surface + WAVES * crest - (1 - led.h if FROM_TOP else led.h)


def _mix(a, b, share):
    return tuple(x + (y - x) * share for x, y in zip(a, b, strict=True))


def color(led, t):
    crest = wave(led, t)
    d = depth(led, t, crest)
    if d > 0:
        water = _mix(SHALLOW, DEEP, min(1.0, d / DEPTH))
        s = SHIMMER_SCALE
        ripple = noise(led.nx * s, led.ny * s + t, led.nz * s, seed=3)
        base = tuple(c * (1 + SHIMMER * (ripple - 0.5) * 2) for c in water)
    else:
        base = AIR
    width, strength = FOAM * (1 + CREST_FOAM * max(0.0, crest)), 1.0
    if (f := froth(t)) > 0:
        s = FROTH_SCALE
        n = noise(led.nx * s, led.ny * s, led.nz * s + FROTH_SPEED * t, seed=5)
        bubbles = max(0.0, min(1.0, (n - 0.5) * 3 + 0.5))
        # Frothing patches swell up the tree, and the foam between them breaks up.
        width *= 1 + FROTH * f * bubbles
        strength = 1 - 0.8 * f * (1 - bubbles)
    return _mix(base, FOAM_COLOR, strength * math.exp(-((d / width) ** 2)))

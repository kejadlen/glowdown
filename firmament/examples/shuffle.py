"""Shuffle: plays the other examples in a random order, crossfading from one to the next.

The order is a shuffled deck of PLAYLIST, dealt one effect every DWELL seconds and reshuffled
when it runs out, never playing the same effect twice in a row. Each deck's shuffle is
seeded by its number, so any moment plays the same thing every time. Each effect starts from
its own beginning when it comes up. `stream` reloads this file when it changes, but not the
effects it plays; save this file to pick up a change to one of them.
"""

import functools
import random
from pathlib import Path

from firmament.effects import load

PLAYLIST = (
    "cane",
    "drift",
    "fill",
    "fire",
    "fireflies",
    "fireworks",
    "heart",
    "rainbow",
    "ring",
    "ripples",
    "snow",
    "sun",
    "sweep",
)
DWELL = 30.0  # Seconds each effect plays, counting its fade in.
FADE = 2.0  # Seconds the crossfade into each effect takes.

EFFECTS = {name: load(Path(__file__).parent / f"{name}.py") for name in PLAYLIST}


def _shuffled(n):
    order = list(PLAYLIST)
    random.Random(n).shuffle(order)
    return order


@functools.lru_cache(maxsize=4)
def _deck(n):
    """The order of deck `n`: PLAYLIST shuffled, starting with something deck `n - 1` didn't end on."""
    order = _shuffled(n)
    # Swapping a deck's first two never moves its last, so the shuffle alone says how the
    # previous deck ends, with no need to work back through every deck before it.
    if n > 0 and len(order) > 2 and order[0] == _shuffled(n - 1)[-1]:
        order[0], order[1] = order[1], order[0]
    return tuple(order)


def playing(t):
    """Which effect is on at time `t`, when it started, and which one it's fading in from."""
    slot = int(t // DWELL)

    def dealt(k):
        return _deck(k // len(PLAYLIST))[k % len(PLAYLIST)]

    return dealt(slot), slot * DWELL, dealt(slot - 1) if slot > 0 else None


def _rgb(name, value):
    # `render` checks what an effect returns, but a crossfade blends two first.
    if not isinstance(value, tuple | list) or len(value) != 3:
        raise TypeError(f"{name}.py returned {value!r}, not (r, g, b)")
    return value


def color(led, t):
    name, start, previous = playing(t)
    now = EFFECTS[name](led, t - start)
    into = (t - start) / FADE
    if previous is None or into >= 1:
        return now
    before = _rgb(previous, EFFECTS[previous](led, t - start + DWELL))
    now = _rgb(name, now)
    return tuple(b + (n - b) * into for b, n in zip(before, now, strict=True))

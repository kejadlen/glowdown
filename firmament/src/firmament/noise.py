"""Smooth 3D value noise for effects: nearby points get similar values, distant ones don't.

An effect sees one LED at a time, so a pattern that should be coherent across the tree
has to come from a field over space. Sampled at an LED's normalized position, this one
gives LEDs that are close in the room similar values, however far apart they are on the
string.
"""

import math


def noise(x: float, y: float, z: float, *, octaves: int = 1, seed: int = 0) -> float:
    """The noise at (x, y, z), 0 to 1, with features about one unit across.

    Each extra octave adds detail at half the size and half the weight. The same point and
    seed always give the same value.
    """
    total, weight, scale = 0.0, 1.0, 1.0
    for octave in range(octaves):
        total += weight * _value(x * scale, y * scale, z * scale, seed + octave)
        weight, scale = weight / 2, scale * 2
    return total / (2 - 2 / 2**octaves)


def _value(x: float, y: float, z: float, seed: int) -> float:
    """Random values at the integer lattice, blended smoothly between them."""
    x0, y0, z0 = math.floor(x), math.floor(y), math.floor(z)
    fx, fy, fz = _fade(x - x0), _fade(y - y0), _fade(z - z0)

    def at(i: int, j: int, k: int) -> float:
        return _lattice(x0 + i, y0 + j, z0 + k, seed)

    def lerp(a: float, b: float, t: float) -> float:
        return a + (b - a) * t

    return lerp(
        lerp(lerp(at(0, 0, 0), at(1, 0, 0), fx), lerp(at(0, 1, 0), at(1, 1, 0), fx), fy),
        lerp(lerp(at(0, 0, 1), at(1, 0, 1), fx), lerp(at(0, 1, 1), at(1, 1, 1), fx), fy),
        fz,
    )


def _fade(t: float) -> float:
    # Smoothstep, so the blend has no kinks at lattice planes.
    return t * t * (3 - 2 * t)


def _lattice(x: int, y: int, z: int, seed: int) -> float:
    """A pseudorandom value, 0 to 1, for a lattice point."""
    h = (x * 374761393 + y * 668265263 + z * 1274126177 + seed * 2246822519) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 3266489917) & 0xFFFFFFFF
    return (h ^ (h >> 16)) / 0xFFFFFFFF

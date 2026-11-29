"""Unwrap the tree into a WLED 2D ledmap, so WLED's own 2D effects wrap around it.

Columns go around the axis and rows go down from the top. The middle column faces where the
capture started, the columns increase to the right as seen from there, and the seam is at the
back. Height and angle are the ones effects see in the server: around the cone's axis when the
map has one, otherwise a vertical line through the middle of the LEDs, with height spanning the
LEDs that can light.

WLED reads `map` row by row from the top-left, each entry the physical LED drawn in that cell or
-1 for a gap (`deserializeMap` in wled00/FX_fcn.cpp). Only `ledmap.json` sets the matrix size,
from `width` and `height`, and only at boot.
"""

import itertools
import json
import math
from collections.abc import Sequence
from dataclasses import dataclass

import numpy as np

from firmament.cone import Cone
from firmament.positions import Led

# WLED clamps a ledmap's width and height to this.
MAX_SIDE = 255
GAP = -1
# How far, in cells, `fit` lets an LED land from its spot: its own cell or about one over.
MAX_DRIFT = 1.5
# How much longer each side of the next grid `fit` tries is.
GROWTH = 1.1


@dataclass(frozen=True)
class Ledmap:
    width: int
    height: int
    cells: list[int]  # Row by row from the top-left: the LED drawn there, or GAP.
    moved: int  # LEDs that lost their own cell to another LED and took a nearby one.
    farthest: float  # The farthest any LED landed from its spot, in cells.

    def json(self) -> str:
        # No spaces: WLED's reader treats a space after a number as malformed.
        doc = {"width": self.width, "height": self.height, "map": self.cells}
        return json.dumps(doc, separators=(",", ":"))


def fit(leds: Sequence[Led], cone: Cone | None) -> Ledmap:
    """The coarsest ledmap that puts every LED within MAX_DRIFT cells of its spot.

    It starts from cells about as far apart as neighboring LEDs, around the widest part of the
    tree and up its height, and makes the grid finer until the LEDs fit. Where the LEDs crowd
    together, as on the side of a tree the capture saw, that takes a finer grid than average
    spacing gives.
    """
    width, height = _start_size(leds, cone)
    scale = 1.0
    while True:
        size = (min(math.ceil(width * scale), MAX_SIDE), min(math.ceil(height * scale), MAX_SIDE))
        grid = ledmap(leds, cone, *size)
        if grid.farthest <= MAX_DRIFT or size == (MAX_SIDE, MAX_SIDE):
            return grid
        scale *= GROWTH


def ledmap(leds: Sequence[Led], cone: Cone | None, width: int, height: int) -> Ledmap:
    """Give each LED that can light the cell nearest its spot on the unwrapped tree, closest
    pairs first. An extrapolated LED is never lit, so it gets no cell.

    Raises ValueError if the grid is outside WLED's limits or has fewer cells than LEDs.
    """
    if not (1 <= width <= MAX_SIDE and 1 <= height <= MAX_SIDE):
        raise ValueError(f"a ledmap's width and height must be 1 to {MAX_SIDE}")
    lit = _lit(leds)
    if width * height < len(lit):
        raise ValueError(
            f"a {width}x{height} grid has {width * height} cells, too few for {len(lit)} LEDs"
        )
    around, h = _unwrap(lit, cone)
    # The highest and lowest LEDs sit in the middle of the top and bottom rows.
    spots = np.column_stack([around * width, 0.5 + (1 - h) * (height - 1)])

    # Every LED ends up in one of its len(lit) nearest cells, since the others can take at most
    # len(lit) - 1 of them, so those are the only pairs worth sorting.
    rows, cols = np.divmod(np.arange(width * height), width)
    nearest = min(len(lit), width * height)
    candidates = np.empty((len(lit), nearest), dtype=int)
    distances = np.empty((len(lit), nearest))
    for i, (u, v) in enumerate(spots):
        across = np.abs(cols + 0.5 - u)
        across = np.minimum(across, width - across)  # The grid wraps around the tree.
        distance = np.hypot(across, rows + 0.5 - v)
        candidates[i] = np.argpartition(distance, nearest - 1)[:nearest]
        distances[i] = distance[candidates[i]]
    led_of = np.repeat(np.arange(len(lit)), nearest)
    order = np.lexsort((candidates.ravel(), led_of, distances.ravel()))

    # A spot on the right edge is on the left edge too, around the back of the tree.
    own = np.floor(spots[:, 1]).astype(int) * width + np.floor(spots[:, 0]).astype(int) % width
    cells = [GAP] * (width * height)
    landed: dict[int, float] = {}
    moved = 0
    for pair in order:
        i, cell = int(led_of[pair]), int(candidates.flat[pair])
        if i in landed or cells[cell] != GAP:
            continue
        cells[cell] = lit[i].index
        landed[i] = float(distances.flat[pair])
        moved += int(cell != own[i])
        if len(landed) == len(lit):
            break
    return Ledmap(width, height, cells, moved, max(landed.values()))


def _lit(leds: Sequence[Led]) -> list[Led]:
    lit = [led for led in leds if not led.extrapolated]
    if not lit:
        raise ValueError("every LED is extrapolated, so none can light")
    return lit


def _unwrap(lit: Sequence[Led], cone: Cone | None) -> tuple[np.ndarray, np.ndarray]:
    """Each LED's fraction of the way around from the back, and its height from 0 to 1."""
    points = np.array([[led.x, led.y, led.z] for led in lit])
    axis_x, axis_z = _axis(points, cone)
    theta = np.arctan2(points[:, 0] - axis_x, points[:, 2] - axis_z)
    y = points[:, 1]
    rise = float(np.ptp(y))
    h = (y - y.min()) / rise if rise > 0 else np.zeros_like(y)
    return (theta + math.pi) / (2 * math.pi), h


def _start_size(leds: Sequence[Led], cone: Cone | None) -> tuple[int, int]:
    """Cells about as far apart as neighboring LEDs, with at least one for each LED that can
    light."""
    lit = _lit(leds)
    points = np.array([[led.x, led.y, led.z] for led in lit])
    axis_x, axis_z = _axis(points, cone)
    radius = float(np.max(np.hypot(points[:, 0] - axis_x, points[:, 2] - axis_z)))
    rise = float(np.ptp(points[:, 1]))
    spacing = _spacing(leds)
    width = max(round(2 * math.pi * radius / spacing), 1) if spacing > 0 else 1
    height = round(rise / spacing) + 1 if spacing > 0 else 1
    if width * height < len(lit):
        scale = math.sqrt(len(lit) / (width * height))
        width, height = math.ceil(width * scale), math.ceil(height * scale)
    return min(width, MAX_SIDE), min(height, MAX_SIDE)


def _axis(points: np.ndarray, cone: Cone | None) -> tuple[float, float]:
    if cone is not None:
        return cone.axis_x, cone.axis_z
    lo, hi = points.min(axis=0), points.max(axis=0)
    return float((lo[0] + hi[0]) / 2), float((lo[2] + hi[2]) / 2)


def _spacing(leds: Sequence[Led]) -> float:
    """The median distance between neighbors on the string that can both light."""
    gaps = [
        math.dist((a.x, a.y, a.z), (b.x, b.y, b.z))
        for a, b in itertools.pairwise(leds)
        if not (a.extrapolated or b.extrapolated)
    ]
    return float(np.median(gaps)) if gaps else 0.0

"""Print how close the cone fit on a solved capture sits to each limit in cone.py.

Run after `firmament solve` has written leds.csv, with that file:

    uv run python scripts/cone_margins.py data/4963c64bd2/leds.csv

A file from before the `suspect` column has no dropped placements in it, so this
drops the suspects the design names for that capture by index instead.
"""

import csv
import itertools
import sys
from pathlib import Path

import numpy as np

from firmament.cone import MAX_AXIS_SPREAD, MAX_RADIAL_RESIDUAL, Cone

BANDS = 4


def margins(path: Path) -> None:
    with open(path, newline="", encoding="utf-8") as f:
        rows = list(csv.DictReader(f))
    if "suspect" in rows[0]:
        dropped = {int(r["index"]) for r in rows if r["suspect"] == "1"}
    else:
        dropped = {11, 177, 180, 189, 225, 274, 280, 373, 389}
    kept = [r for r in rows if int(r["views"]) > 0 and int(r["index"]) not in dropped]
    points = np.array([[float(r["x"]), float(r["y"]), float(r["z"])] for r in kept])
    flags = {
        "suspect": sum(r.get("suspect") == "1" for r in rows),
        "extrapolated": sum(r.get("extrapolated") == "1" for r in rows),
        "interpolated": sum(int(r["views"]) == 0 for r in rows),
    }
    print(f"{len(rows)} LEDs, {len(kept)} placed and trusted, {len(dropped)} dropped")
    print(f"flags: {flags}")
    cone = Cone.fit(points)
    print(f"fit: {cone}")

    x, y, z = points.T
    edges = np.quantile(y, np.linspace(0, 1, BANDS + 1))
    axes = np.array(
        [
            _circle(x[in_band], z[in_band])[:2]
            for in_band in ((y >= lo) & (y <= hi) for lo, hi in itertools.pairwise(edges))
        ]
    )
    spread = float(np.sqrt(np.mean(np.sum((axes - axes.mean(axis=0)) ** 2, axis=1))))
    radius = np.hypot(x - cone.axis_x, z - cone.axis_z)
    residual = float(np.percentile(np.abs(radius - cone.radius(y)), 90))
    base = float(radius.max())
    mean = float(radius.mean())
    rows_ = [
        ("axis spread / base radius", spread / base, MAX_AXIS_SPREAD),
        ("radial p90 / mean radius", residual / mean, MAX_RADIAL_RESIDUAL),
        ("slope", cone.slope, None),
    ]
    print(f"{'stat':30s} {'value':>8s} {'limit':>8s}  margin")
    for name, value, limit in rows_:
        if limit is None:
            print(f"{name:30s} {value:8.3f}     0.050  {value - 0.05:+.3f}")
        else:
            print(f"{name:30s} {value:8.3f} {limit:8.3f}  {limit - value:+.3f}")
    print(f"base radius {base:.2f} m, mean radius {mean:.2f} m")


def _circle(x: np.ndarray, z: np.ndarray):
    A = np.column_stack([2 * x, 2 * z, np.ones_like(x)])
    (cx, cz, c), *_ = np.linalg.lstsq(A, x * x + z * z, rcond=None)
    return cx, cz, float(np.sqrt(c + cx * cx + cz * cz))


if __name__ == "__main__":
    margins(Path(sys.argv[1]))

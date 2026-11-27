"""Read and write LED positions, as defined in SPEC.md (LED positions)."""

import csv
import math
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

from firmament.codes import MAX_LEDS
from firmament.cone import Cone
from firmament.pattern import MIN_LEDS

COLUMNS = ("index", "x", "y", "z", "views")
# Written but not required: positions files from before them exist.
FLAG_COLUMNS = ("suspect", "extrapolated")
# The fitted cone, repeated on every row so readers that don't know it skip a column, per
# SPEC.md, rather than choke on a header line. Absent when the fit raised.
CONE_COLUMNS = ("cone_axis_x", "cone_axis_z", "cone_apex_y", "cone_slope")


@dataclass(frozen=True)
class Led:
    index: int
    x: float
    y: float
    z: float
    views: int
    suspect: bool  # The solver placed this LED, then dropped the placement as a bad reading.
    extrapolated: bool  # Placed past a strand's last placed LED, with no anchor on one side.


def read_leds(path: Path) -> tuple[list[Led], Cone | None]:
    """Read `leds.csv` into its LEDs and fitted cone, if it has one.

    Raises ValueError with the line number of the first problem.
    """
    with open(path, newline="", encoding="utf-8") as f:
        reader = csv.DictReader(f)
        missing = [c for c in COLUMNS if c not in (reader.fieldnames or [])]
        if missing:
            raise ValueError(f"{path}: missing column {', '.join(missing)}")
        present = [c for c in CONE_COLUMNS if c in (reader.fieldnames or [])]
        if 0 < len(present) < len(CONE_COLUMNS):
            rest = [c for c in CONE_COLUMNS if c not in present]
            raise ValueError(f"{path}: missing column {', '.join(rest)}")
        leds = []
        cone = None
        for row in reader:
            leds.append(_led(row, reader.line_num, path))
            if cone is None and len(present) == len(CONE_COLUMNS):
                cone = _cone(row, reader.line_num, path)
    for expected, led in enumerate(leds):
        if led.index != expected:
            raise ValueError(f"{path}: expected LED {expected} next, found {led.index}")
    if not MIN_LEDS <= len(leds) <= MAX_LEDS:
        raise ValueError(f"{path}: {len(leds)} LEDs is outside {MIN_LEDS} to {MAX_LEDS}")
    return leds, cone


def write_leds(path: Path, leds: Sequence[Led], cone: Cone | None = None) -> None:
    columns = COLUMNS + FLAG_COLUMNS + (CONE_COLUMNS if cone is not None else ())
    cone_values = (
        [f"{cone.axis_x:.4f}", f"{cone.axis_z:.4f}", f"{cone.apex_y:.4f}", f"{cone.slope:.4f}"]
        if cone is not None
        else []
    )
    with open(path, "w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(columns)
        for led in leds:
            writer.writerow(
                [
                    led.index,
                    *(f"{v:.4f}" for v in (led.x, led.y, led.z)),
                    led.views,
                    int(led.suspect),
                    int(led.extrapolated),
                    *cone_values,
                ]
            )


def _led(row: dict[str, str], line: int, path: Path) -> Led:
    try:
        index, views = int(row["index"]), int(row["views"])
        x, y, z = (float(row[c]) for c in "xyz")
    except (TypeError, ValueError):
        raise ValueError(
            f"{path}, line {line}: expected whole numbers for index and views, "
            "and numbers for x, y, and z"
        ) from None
    if not all(math.isfinite(v) for v in (x, y, z)):
        raise ValueError(f"{path}, line {line}: x, y, and z must be finite")
    if views < 0:
        raise ValueError(f"{path}, line {line}: views must be 0 or more")
    suspect = _flag(row, "suspect", line, path)
    extrapolated = _flag(row, "extrapolated", line, path)
    return Led(index, x, y, z, views, suspect, extrapolated)


def _cone(row: dict[str, str], line: int, path: Path) -> Cone:
    try:
        axis_x, axis_z, apex_y, slope = (float(row[c]) for c in CONE_COLUMNS)
    except (TypeError, ValueError):
        raise ValueError(
            f"{path}, line {line}: expected numbers for {', '.join(CONE_COLUMNS)}"
        ) from None
    if not all(math.isfinite(v) for v in (axis_x, axis_z, apex_y, slope)) or slope <= 0:
        raise ValueError(f"{path}, line {line}: the cone's slope must be positive")
    return Cone(axis_x, axis_z, apex_y, slope)


def _flag(row: dict[str, str], column: str, line: int, path: Path) -> bool:
    text = row.get(column)
    if text is None:
        return False
    if text not in ("0", "1"):
        raise ValueError(f"{path}, line {line}: {column} must be 0 or 1")
    return text == "1"

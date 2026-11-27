"""Read and write LED positions, as defined in SPEC.md (LED positions)."""

import csv
import math
from dataclasses import dataclass
from pathlib import Path

from firmament.codes import MAX_LEDS
from firmament.pattern import MIN_LEDS

# `suspect` and `extrapolated` are written but not required: positions files from before them
# exist.
COLUMNS = ("index", "x", "y", "z", "views")
EXTRA_COLUMNS = ("suspect", "extrapolated")


@dataclass(frozen=True)
class Led:
    index: int
    x: float
    y: float
    z: float
    views: int
    suspect: bool  # The solver placed this LED, then dropped the placement as a bad reading.
    extrapolated: bool  # Placed past a strand's last placed LED, with no anchor on one side.


def read_leds(path: Path) -> list[Led]:
    """Read `leds.csv`, raising ValueError with the line number of the first problem."""
    with open(path, newline="", encoding="utf-8") as f:
        reader = csv.DictReader(f)
        missing = [c for c in COLUMNS if c not in (reader.fieldnames or [])]
        if missing:
            raise ValueError(f"{path}: missing column {', '.join(missing)}")
        leds = [_led(row, reader.line_num, path) for row in reader]
    for expected, led in enumerate(leds):
        if led.index != expected:
            raise ValueError(f"{path}: expected LED {expected} next, found {led.index}")
    if not MIN_LEDS <= len(leds) <= MAX_LEDS:
        raise ValueError(f"{path}: {len(leds)} LEDs is outside {MIN_LEDS} to {MAX_LEDS}")
    return leds


def write_leds(path: Path, leds: list[Led]) -> None:
    with open(path, "w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(COLUMNS + EXTRA_COLUMNS)
        for led in leds:
            writer.writerow(
                [
                    led.index,
                    *(f"{v:.4f}" for v in (led.x, led.y, led.z)),
                    led.views,
                    int(led.suspect),
                    int(led.extrapolated),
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


def _flag(row: dict[str, str], column: str, line: int, path: Path) -> bool:
    text = row.get(column)
    if text is None:
        return False
    if text not in ("0", "1"):
        raise ValueError(f"{path}, line {line}: {column} must be 0 or 1")
    return text == "1"

import json
import math

import numpy as np
import pytest

from firmament.cone import Cone
from firmament.ledmap import GAP, MAX_DRIFT, MAX_SIDE, fit, ledmap
from firmament.positions import Led

CONE = Cone(axis_x=0.0, axis_z=0.0, apex_y=2.0, slope=0.5)


def _at(index: int, theta: float, y: float, extrapolated: bool = False) -> Led:
    """An LED on CONE's surface at `theta` around its axis and height `y`."""
    r = float(CONE.radius(y))
    return Led(index, r * math.sin(theta), y, r * math.cos(theta), 1, False, extrapolated)


def _cell(grid, index: int) -> tuple[int, int]:
    """The (column, row) that LED `index` landed in."""
    row, col = divmod(grid.cells.index(index), grid.width)
    return col, row


def _rings(rings: int = 10) -> list[Led]:
    """Rings of 20 LEDs, 0.1 m apart around a 2 m circumference and 0.1 m apart in height, each
    LED in the middle of one cell of a 20-column grid."""
    return [_on_ring(ring * 20 + col, col, ring) for ring in range(rings) for col in range(20)]


def _on_ring(index: int, col: int, ring: int) -> Led:
    theta = 2 * math.pi * (col + 0.5) / 20 - math.pi
    radius = 1 / math.pi
    return Led(
        index, radius * math.sin(theta), ring * 0.1, radius * math.cos(theta), 1, False, False
    )


def test_unwraps_front_to_the_middle_right_to_the_right_and_top_to_the_top():
    leds = [_at(0, 0.0, 0.0), _at(1, math.pi / 2, 0.0), _at(2, -math.pi / 2, 1.0)]

    grid = ledmap(leds, CONE, 3, 2)

    assert _cell(grid, 0) == (1, 1)
    assert _cell(grid, 1) == (2, 1)
    assert _cell(grid, 2) == (0, 0)
    assert grid.cells.count(GAP) == 3
    assert grid.moved == 0


def test_measures_angle_around_the_middle_of_the_leds_without_a_cone():
    # Around the origin, they'd all face nearly the same way: +x.
    leds = [
        Led(0, 10.0, 0.0, 1.0, 1, False, False),
        Led(1, 11.0, 0.0, 0.0, 1, False, False),
        Led(2, 9.0, 0.0, 0.0, 1, False, False),
        Led(3, 10.5, 0.0, -1.0, 1, False, False),
    ]

    grid = ledmap(leds, None, 5, 1)

    assert grid.cells == [GAP, 2, 0, 1, 3]


def test_leaves_extrapolated_leds_out():
    leds = [_at(0, 0.1, 0.0), _at(1, 0.1, 0.5), _at(2, 0.1, 5.0, extrapolated=True)]

    grid = ledmap(leds, CONE, 1, 3)

    # The extrapolated LED's height doesn't stretch the rows: LED 1 is the top.
    assert grid.cells == [1, GAP, 0]


def test_moves_an_led_that_loses_its_cell_to_the_nearest_free_one_across_the_seam():
    # Both face the back, just right of the seam, so they want column 0; across the seam,
    # column 3 is as close as column 0, and column 1 is farther.
    leds = [_at(i, -math.pi + 0.01, 0.5) for i in range(2)]

    grid = ledmap(leds, CONE, 4, 1)

    assert grid.cells == [0, GAP, GAP, 1]
    assert grid.moved == 1
    assert grid.farthest == pytest.approx(0.5, abs=0.01)


def test_puts_every_led_that_can_light_in_exactly_one_cell():
    rng = np.random.default_rng(7)
    for _ in range(20):
        n = int(rng.integers(2, 60))
        leds = [
            _at(i, rng.uniform(-math.pi, math.pi), rng.uniform(0, 1.5), rng.random() < 0.1)
            for i in range(n)
        ]
        lit = sorted(led.index for led in leds if not led.extrapolated)
        if not lit:
            continue
        width = int(rng.integers(1, 12))
        height = math.ceil(len(lit) / width) + int(rng.integers(0, 3))

        grid = ledmap(leds, CONE, width, height)

        assert len(grid.cells) == width * height
        assert sorted(c for c in grid.cells if c != GAP) == lit


def test_rejects_grids_wled_cant_take_or_the_leds_dont_fit():
    leds = [_at(i, 0.0, float(i) / 10) for i in range(3)]

    with pytest.raises(ValueError, match="1 to 255"):
        ledmap(leds, CONE, MAX_SIDE + 1, 1)
    with pytest.raises(ValueError, match="1 to 255"):
        ledmap(leds, CONE, 1, 0)
    with pytest.raises(ValueError, match="2 cells, too few for 3 LEDs"):
        ledmap(leds, CONE, 2, 1)


def test_rejects_a_map_with_no_led_that_can_light():
    leds = [_at(i, 0.0, float(i) / 10, extrapolated=True) for i in range(2)]

    with pytest.raises(ValueError, match="none can light"):
        ledmap(leds, CONE, 2, 2)
    with pytest.raises(ValueError, match="none can light"):
        fit(leds, CONE)


def test_writes_compact_json_with_the_grid_size():
    grid = ledmap([_at(0, 0.0, 0.0), _at(1, 0.0, 1.0)], CONE, 1, 3)

    text = grid.json()

    assert " " not in text
    assert json.loads(text) == {"width": 1, "height": 3, "map": [1, -1, 0]}


def test_fit_spaces_cells_like_the_leds_when_theyre_spread_evenly():
    grid = fit(_rings(), None)

    assert (grid.width, grid.height) == (20, 10)
    assert grid.moved == 0
    assert grid.farthest == pytest.approx(0.0, abs=1e-9)


def test_fit_makes_the_grid_finer_where_leds_crowd_together():
    # A second LED in each cell of the two columns facing the front.
    crowd = [_on_ring(200 + ring * 2 + j, 9 + j, ring) for ring in range(10) for j in range(2)]
    leds = _rings() + crowd

    grid = fit(leds, None)

    # Even spacing, with a cell for each LED, gives 21x11, where the crowd spills too far.
    assert ledmap(leds, None, 21, 11).farthest > MAX_DRIFT
    assert grid.width > 21 and grid.height > 11
    assert grid.farthest <= MAX_DRIFT

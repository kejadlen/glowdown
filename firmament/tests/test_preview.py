import math

import pytest

from firmament.cone import Cone
from firmament.positions import Led
from firmament.preview import CONE_RIBS, CONE_RINGS, group, groups, label, wireframe


def _led(index: int, views: int, suspect: bool = False, extrapolated: bool = False) -> Led:
    return Led(index, 0.0, 0.0, 0.0, views, suspect, extrapolated)


def test_groups_sort_each_led_into_one_group():
    leds = [
        _led(0, 2),
        _led(1, 0),
        _led(2, 1),
        _led(3, 0),
        _led(4, 0, suspect=True),
        _led(5, 0, extrapolated=True),
    ]

    assert groups(leds) == {
        "seen": [0, 2],
        "suspect": [4],
        "extrapolated": [5],
        "interpolated": [1, 3],
    }


def test_a_suspect_past_a_strands_end_is_a_suspect_first():
    assert group(_led(0, 0, suspect=True, extrapolated=True)) == "suspect"


def test_label_says_how_each_led_was_placed():
    assert [label(_led(4, v)) for v in (0, 1, 3)] == [
        "LED 4, interpolated",
        "LED 4, 1 view",
        "LED 4, 3 views",
    ]
    assert label(_led(4, 0, suspect=True)) == "LED 4, suspect"
    assert label(_led(4, 0, extrapolated=True)) == "LED 4, extrapolated"


def test_wireframe_puts_every_ring_rib_on_the_cones_surface():
    cone = Cone(axis_x=0.5, axis_z=-0.5, apex_y=2.0, slope=0.25)
    leds = [Led(0, 0.0, -1.0, 0.0, 1, False, False), Led(1, 0.0, 0.0, 0.0, 1, False, False)]

    strips = wireframe(cone, leds)
    assert len(strips) == CONE_RINGS + CONE_RIBS
    for strip in strips:
        for x, y, z in strip:
            assert -1.0 <= y <= 0.0
            assert math.hypot(x - 0.5, z + 0.5) == pytest.approx(0.25 * (2.0 - y), abs=1e-9)


def test_wireframe_rings_span_the_leds_heights():
    cone = Cone(axis_x=0.0, axis_z=0.0, apex_y=2.0, slope=0.25)
    leds = [Led(0, 0.0, 0.25, 0.0, 1, False, False), Led(1, 0.0, 1.5, 0.0, 1, False, False)]

    rings = wireframe(cone, leds)[:CONE_RINGS]

    assert [round(ring[0][1], 3) for ring in rings] == [0.25, 0.5, 0.75, 1.0, 1.25, 1.5]


def test_wireframe_stops_at_the_apex():
    # LEDs above the apex are off the tree; without the clamp, a negative radius flips each
    # rib through the axis and draws a mirror cone above it.
    cone = Cone(axis_x=0.0, axis_z=0.0, apex_y=0.1, slope=0.25)
    leds = [Led(0, 0.0, 0.0, 0.0, 1, False, False), Led(1, 0.0, 1.0, 0.0, 1, False, False)]

    strips = wireframe(cone, leds)

    for strip in strips:
        for x, y, z in strip:
            assert y <= 0.1 + 1e-9
            assert math.hypot(x, z) == pytest.approx(0.25 * (0.1 - y), abs=1e-9)

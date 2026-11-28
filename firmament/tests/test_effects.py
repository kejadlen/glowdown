import math
import os
from pathlib import Path

import pytest

from firmament.cone import Cone
from firmament.effects import EffectError, LiveEffect, effect_leds, load, render, scale
from firmament.positions import Led

LEDS = effect_leds([Led(0, 0.0, 0.0, 0.0, 1, False, False), Led(1, 0.0, 1.0, 0.0, 0, False, False)])


def _effect(tmp_path, source, name="effect.py"):
    path = tmp_path / name
    path.write_text(source)
    return path


def _save(path, source):
    """Rewrite the file with a newer mtime, as an editor's save would."""
    stat = path.stat()
    path.write_text(source)
    os.utime(path, ns=(stat.st_atime_ns, stat.st_mtime_ns + 1_000_000_000))


def test_renders_each_led_from_its_position_and_time(tmp_path):
    color = load(_effect(tmp_path, "def color(led, t):\n    return (led.index, led.y * 100, t)\n"))
    assert render(color, LEDS, 7.0, tmp_path) == bytes([0, 0, 7, 1, 100, 7])


def test_clamps_and_rounds_channels(tmp_path):
    color = load(_effect(tmp_path, "def color(led, t):\n    return [-5, 300, 12.6]\n"))
    assert render(color, LEDS[:1], 0, tmp_path) == bytes([0, 255, 13])


@pytest.mark.parametrize(
    ("returned", "match"),
    [
        ("None", "expected \\(r, g, b\\)"),
        ("(1, 2)", "expected \\(r, g, b\\)"),
        ("'abc'", "expected \\(r, g, b\\)"),
        ("(1, 2, 'x')", "expected numbers"),
        ("(1, 2, float('nan'))", "expected numbers"),
        ("(1, 2, True)", "expected numbers"),
    ],
)
def test_rejects_values_that_arent_colors(tmp_path, returned, match):
    color = load(_effect(tmp_path, f"def color(led, t):\n    return {returned}\n"))
    with pytest.raises(EffectError, match=f"for LED 0; {match}"):
        render(color, LEDS, 0, tmp_path)


def test_reports_the_effect_files_line_for_an_error(tmp_path):
    path = _effect(tmp_path, "def color(led, t):\n    return 1 / 0\n")
    with pytest.raises(EffectError, match="effect.py:2: ZeroDivisionError"):
        render(load(path), LEDS, 0, path)


@pytest.mark.parametrize(
    ("source", "match"),
    [
        ("def color(led, t)\n", "effect.py:1: SyntaxError"),
        ("x = 1\n\nraise RuntimeError('boom')\n", "effect.py:3: RuntimeError: boom"),
        ("def colour(led, t):\n    return (0, 0, 0)\n", "doesn't define color\\(led, t\\)"),
    ],
)
def test_load_rejects_broken_files(tmp_path, source, match):
    with pytest.raises(EffectError, match=match):
        load(_effect(tmp_path, source))


def test_effect_leds_add_normalized_and_cylindrical_coordinates():
    leds = [
        Led(0, 1, 0, 0, 1, False, False),
        Led(1, -1, 2, 0, 1, False, False),
        Led(2, 0, 1, -1, 0, False, False),
        Led(3, 0, 1, 1, 0, False, False),
    ]
    expected = [
        (0.0, 1.0, math.pi / 2, 1.0, -1.0, 0.0),
        (1.0, 1.0, -math.pi / 2, -1.0, 1.0, 0.0),
        (0.5, 1.0, math.pi, 0.0, 0.0, -1.0),
        (0.5, 1.0, 0.0, 0.0, 0.0, 1.0),
    ]
    for e, want in zip(effect_leds(leds), expected, strict=True):
        assert (e.h, e.r, e.theta, e.nx, e.ny, e.nz) == pytest.approx(want)


def test_effect_leds_keep_each_leds_position():
    led = effect_leds([Led(0, 1, 2, 3, 4, False, False), Led(1, 5, 6, 7, 0, False, False)])[0]
    assert (led.index, led.x, led.y, led.z, led.views) == (0, 1, 2, 3, 4)


def test_normalized_positions_keep_proportions():
    near, far = effect_leds([Led(0, 0, 0, 0, 1, False, False), Led(1, 4, 1, 0, 1, False, False)])
    assert (near.nx, near.ny, near.nz) == pytest.approx((-1.0, -0.25, 0.0))
    assert (far.nx, far.ny, far.nz) == pytest.approx((1.0, 0.25, 0.0))


def test_a_map_with_no_extent_gets_zeros():
    led = effect_leds([Led(0, 1, 1, 1, 1, False, False), Led(1, 1, 1, 1, 1, False, False)])[0]
    assert (led.h, led.r, led.theta, led.nx, led.ny, led.nz) == (0, 0, 0, 0, 0, 0)


def test_scale_applies_brightness():
    assert scale(bytes([255, 128, 0]), 64) == bytes([64, 32, 0])


class TestLiveEffect:
    def test_reloads_when_the_file_changes(self, tmp_path):
        path = _effect(tmp_path, "def color(led, t):\n    return (1, 1, 1)\n")
        reports: list[str] = []
        live = LiveEffect(path, reports.append)
        assert live.frame(LEDS, 0) == bytes([1] * 6)
        _save(path, "def color(led, t):\n    return (2, 2, 2)\n")
        assert live.frame(LEDS, 0) == bytes([2] * 6)
        assert reports == ["reloaded effect.py"]

    def test_keeps_playing_when_a_save_doesnt_load(self, tmp_path):
        path = _effect(tmp_path, "def color(led, t):\n    return (1, 1, 1)\n")
        reports: list[str] = []
        live = LiveEffect(path, reports.append)
        live.frame(LEDS, 0)
        _save(path, "def color(led, t)\n")
        assert live.frame(LEDS, 0) == bytes([1] * 6)
        assert live.frame(LEDS, 0) == bytes([1] * 6)
        assert reports == ["effect.py:1: SyntaxError: expected ':'; keeping the current version"]

    def test_goes_back_to_the_last_working_version_when_a_save_fails_to_render(self, tmp_path):
        path = _effect(tmp_path, "def color(led, t):\n    return (1, 1, 1)\n")
        reports: list[str] = []
        live = LiveEffect(path, reports.append)
        live.frame(LEDS, 0)
        _save(path, "def color(led, t):\n    return led.w\n")
        assert live.frame(LEDS, 0) == bytes([1] * 6)
        assert live.frame(LEDS, 0) == bytes([1] * 6)
        assert len(reports) == 2
        assert "effect.py:2: AttributeError" in reports[1]
        assert reports[1].endswith("going back to the last version that worked")

    def test_shows_black_until_the_file_changes_when_nothing_works(self, tmp_path):
        path = _effect(tmp_path, "def color(led, t):\n    return (1, 1, 1) if t < 1 else None\n")
        reports: list[str] = []
        live = LiveEffect(path, reports.append)
        assert live.frame(LEDS, 0) == bytes([1] * 6)
        assert live.frame(LEDS, 1) == bytes(6)
        assert live.frame(LEDS, 2) == bytes(6)
        assert len(reports) == 1
        assert reports[0].endswith("showing black until the file changes")
        _save(path, "def color(led, t):\n    return (3, 3, 3)\n")
        assert live.frame(LEDS, 3) == bytes([3] * 6)

    def test_starts_black_when_the_first_load_fails(self, tmp_path):
        reports: list[str] = []
        live = LiveEffect(_effect(tmp_path, "def color(\n"), reports.append)
        assert live.frame(LEDS, 0) == bytes(6)
        assert len(reports) == 1
        assert "keeping" not in reports[0]


def test_effect_leds_measure_r_and_theta_around_the_cones_axis():
    # The map's bounding box is centered at x=1.5, but the cone's axis is at x=1: the LEDs sit
    # on the cone's front (+z, toward where the capture started) and right (+x) sides, so
    # theta is 0 and pi/2 around it.
    cone = Cone(axis_x=1.0, axis_z=0.0, apex_y=2.0, slope=0.5)
    leds = [Led(0, 1.0, 0.0, 1.0, 1, False, False), Led(1, 2.0, 0.0, 0.0, 1, False, False)]

    front, right = effect_leds(leds, cone)

    assert (front.r, front.theta) == pytest.approx((1.0, 0.0))
    assert (right.r, right.theta) == pytest.approx((1.0, math.pi / 2))
    # h and the normalized positions stay centered on the bounding box, a 1 m square here, so
    # each half-meter offset from its center normalizes to 1.
    assert (front.h, front.nx, front.nz) == (0.0, -1.0, 1.0)
    assert (right.h, right.nx, right.nz) == (0.0, 1.0, -1.0)


def test_effect_leds_fall_back_to_the_bounding_box_without_a_cone():
    # Around the bounding box's center, x=1.5, z=0.5, the same two LEDs sit at -45 and 135
    # degrees instead.
    leds = [Led(0, 1.0, 0.0, 1.0, 1, False, False), Led(1, 2.0, 0.0, 0.0, 1, False, False)]

    without, with_none = effect_leds(leds), effect_leds(leds, None)

    assert without == with_none
    assert [e.theta for e in without] == pytest.approx([-0.25 * math.pi, 0.75 * math.pi])
    assert [e.r for e in without] == [1.0, 1.0]  # Both are the farthest from the center.


def test_render_leaves_an_extrapolated_led_black_and_keeps_its_place():
    # The frame has one triple per LED by index, so LED 1's black still occupies its slot.
    leds = effect_leds(
        [
            Led(0, 0.0, 0.0, 0.0, 1, False, False),
            Led(1, 0.0, 1.0, 0.0, 0, False, True),
            Led(2, 0.0, 2.0, 0.0, 1, False, False),
        ]
    )
    calls = []

    def white(led, t):
        calls.append(led.index)
        return (255, 255, 255)

    frame = render(white, leds, 0.0, Path("effect.py"))

    assert frame == bytes([255] * 3 + [0] * 3 + [255] * 3)
    assert calls == [0, 2]


def test_an_extrapolated_led_doesnt_stretch_the_ranges():
    # A guess 5 m past the end of the string would otherwise put the real LEDs at h <= 1/6.
    cone = Cone(axis_x=0.0, axis_z=0.0, apex_y=2.0, slope=0.5)
    leds = [
        Led(0, 1.0, 0.0, 0.0, 1, False, False),
        Led(1, 0.5, 1.0, 0.0, 1, False, False),
        Led(2, 4.0, 6.0, 0.0, 0, False, True),
    ]

    low, high, guess = effect_leds(leds, cone)

    assert (low.h, high.h) == (0.0, 1.0)
    assert (low.r, high.r) == (1.0, 0.5)
    assert (low.ny, high.ny) == (-1.0, 1.0)
    assert guess.h > 1 and guess.r > 1


def test_a_map_of_only_extrapolated_leds_still_gets_coordinates():
    leds = [Led(0, 0.0, 0.0, 0.0, 0, False, True), Led(1, 0.0, 1.0, 0.0, 0, False, True)]

    assert [e.h for e in effect_leds(leds)] == [0.0, 1.0]


def test_render_still_paints_a_suspect():
    # A dropped placement was re-interpolated from real neighbors; it's a guess worth showing.
    leds = effect_leds([Led(0, 0.0, 0.0, 0.0, 0, True, False)])

    assert render(lambda led, t: (9, 9, 9), leds, 0.0, Path("e.py")) == bytes([9] * 3)

"""The example effects, checked against a small cone of LEDs rather than by eye."""

import math
from pathlib import Path

import pytest

from firmament.effects import effect_leds, load, render
from firmament.positions import Led

EXAMPLES = Path(__file__).parent.parent / "examples"


def _tree(strands: int = 1, turns: float = 2.5) -> list[Led]:
    """Strands wrapping a 2 m cone, 50 LEDs each 10 cm apart, climbing 4 cm per LED.

    That matches the first tree capture's spacing, so a test on this tree sees the band
    thickness and neighbor timing the real one does.
    """
    leds = []
    for s in range(strands):
        for i in range(50):
            index = s * 50 + i
            theta = 2 * math.pi * turns * i / 49 + 2 * math.pi * s / strands
            y = -1.0 + 2.0 * i / 49
            r = 0.5 * (1 - (y + 1.0) / 2.2)
            leds.append(
                Led(index, r * math.sin(theta), y, -2.0 + r * math.cos(theta), 1, False, False)
            )
    return leds


def _lit(color, leds, t) -> set[int]:
    """The LEDs the sweep has lit, as opposed to the faint rest color every LED carries."""
    frame = render(color, leds, t, Path("effect.py"))
    rest = _rest(color)
    return {i for i in range(len(leds)) if tuple(frame[3 * i : 3 * i + 3]) not in (rest, (0, 0, 0))}


def _rest(color) -> tuple[int, ...]:
    return color.__globals__["REST"]


class TestSweep:
    @pytest.fixture
    def sweep(self):
        return load(EXAMPLES / "sweep.py")

    def test_every_pass_reaches_every_led(self, sweep):
        leds = effect_leds(_tree())
        rest = _rest(sweep)
        passes = len(sweep.__globals__["PASSES"])

        seconds = sweep.__globals__["SECONDS_PER_PASS"]
        for k in range(passes):
            seen = set()
            for step in range(600):
                frame = render(sweep, leds, (k + step / 600) * seconds, Path("sweep.py"))
                seen |= {i for i in range(len(leds)) if tuple(frame[3 * i : 3 * i + 3]) != rest}
            assert seen == set(range(len(leds))), f"pass {k} missed some LEDs"

    def test_the_band_is_a_slice_not_the_whole_tree(self, sweep):
        leds = effect_leds(_tree(strands=8))

        lit = _lit(sweep, leds, 1.5)

        assert 0 < len(lit) < len(leds) / 2

    def test_cycles_through_every_pass(self, sweep):
        leds = effect_leds(_tree())
        # Midway through pass 0, and again one full cycle later: the same LEDs are lit.
        seconds = sweep.__globals__["SECONDS_PER_PASS"]
        period = seconds * len(sweep.__globals__["PASSES"])
        one = _lit(sweep, leds, seconds / 2)
        again = _lit(sweep, leds, seconds / 2 + period)

        assert one and one == again

    def test_a_misplaced_led_flashes_out_of_step(self, sweep):
        # LED 30 sits in the middle of the tree. Moved half a meter sideways, it lights when
        # the plane is far from its neighbors, which is what makes a bad map visible.
        leds = _tree()
        moved = list(leds)
        x, y, z = moved[30].x + 0.5, moved[30].y, moved[30].z
        moved[30] = Led(30, x, y, z, 1, False, False)
        good, bad = effect_leds(leds), effect_leds(moved)

        good_time = self._first_lit(sweep, good, 30)
        bad_time = self._first_lit(sweep, bad, 30)
        neighbor_time = self._first_lit(sweep, bad, 29)

        # On a good map, LED 30 lights within a few frames of its neighbor; moved, it's
        # well outside the band. The band takes about 0.15 s to pass a point, so the gap
        # is scaled by the pass length.
        seconds = sweep.__globals__["SECONDS_PER_PASS"]
        assert abs(good_time - neighbor_time) < 0.02 * seconds
        assert abs(bad_time - neighbor_time) > 0.03 * seconds

    @staticmethod
    def _first_lit(color, leds, index) -> float:
        rest = _rest(color)
        for step in range(2000):
            t = step / 200
            frame = render(color, leds, t, Path("sweep.py"))
            if tuple(frame[3 * index : 3 * index + 3]) != rest:
                return t
        raise AssertionError(f"LED {index} never lit")


class TestWipeAll:
    def test_every_pass_paints_the_whole_tree_eventually(self):
        wipe = load(EXAMPLES / "wipe_all.py")
        leds = effect_leds(_tree())
        passes = len(wipe.__globals__["WIPES"])

        seconds = wipe.__globals__["SECONDS_PER_PASS"]
        for k in range(passes):
            colors = set()
            for step in range(200):
                frame = render(wipe, leds, (k + step / 200) * seconds, Path("wipe_all.py"))
                colors |= {tuple(frame[3 * i : 3 * i + 3]) for i in range(len(leds))}
            assert wipe.__globals__["COLORS"][k] in colors

    def test_uses_every_direction(self):
        wipe = load(EXAMPLES / "wipe_all.py")
        leds = effect_leds(_tree())

        assert len(wipe.__globals__["WIPES"]) == 5
        assert all(wipe(led, 1.0) is not None for led in leds)

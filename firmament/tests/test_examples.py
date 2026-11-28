"""The example effects, checked against a small cone of LEDs rather than by eye."""

import dataclasses
import itertools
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


class TestRainbow:
    def test_every_led_gets_a_color_that_changes_with_height_and_time(self):
        rainbow = load(EXAMPLES / "rainbow.py")
        leds = effect_leds(_tree())

        low = rainbow(leds[0], 0.0)
        high = rainbow(leds[-1], 0.0)
        later = rainbow(leds[0], 1.0)

        assert low != high
        assert low != later
        assert all(0 <= c <= 255 for c in (*low, *high, *later))


class TestCane:
    @pytest.fixture
    def cane(self):
        return load(EXAMPLES / "cane.py")

    @staticmethod
    def _phase(cane, led):
        return led.theta / (2 * math.pi) + cane.__globals__["TWIST"] * led.h

    def test_the_color_depends_only_on_the_stripe_phase(self, cane):
        # The phase theta + TWIST * h is constant along a stripe, so any two LEDs with the
        # same phase, however far apart, are the same color. That's what makes a stripe a
        # continuous diagonal on the unwrapped tree.
        leds = [e for e in effect_leds(_tree(strands=8))]
        stripes = cane.__globals__["STRIPES"]

        for a in leds:
            for b in leds:
                # Skip LEDs within a hair of a stripe's edge, where the hard boundary falls.
                edge = abs((self._phase(cane, a) * stripes) % 1.0 - 0.5)
                if edge > 0.48:
                    continue
                if abs(self._phase(cane, a) - self._phase(cane, b)) < 0.005:
                    assert cane(a, 0.0) == cane(b, 0.0), (a.index, b.index)

    def test_a_stripe_climbs_twist_turns_over_the_tree(self, cane):
        # The phase theta + TWIST * h is constant along a stripe, so from the bottom to the
        # top the angle drops by TWIST turns: a bottom LED and a top LED with the same phase
        # are on the same stripe.
        leds = effect_leds(_tree(strands=8))
        twist = cane.__globals__["TWIST"]
        bottom = [e for e in leds if e.h < 0.05]
        top = [e for e in leds if e.h > 0.95]

        def phase(e):
            return e.theta / (2 * math.pi) + twist * e.h

        def same_phase(a, b):
            return abs((phase(a) - phase(b) + 0.5) % 1.0 - 0.5) < 0.005

        pairs = [(a, b) for a in bottom for b in top if same_phase(a, b)]
        assert pairs, "no top LED continues a bottom stripe"
        for a, b in pairs:
            assert cane(a, 0) == cane(b, 0), (a.index, b.index)

    def test_the_white_is_wider_than_the_red(self, cane):
        # Over a whole period, the red occupies RED_SHARE of it, at every angle: that's what
        # makes it read as a candy cane rather than a barber pole.
        leds = effect_leds(_tree(strands=8))
        red = cane.__globals__["RED"]
        share = cane.__globals__["RED_SHARE"]
        colors = [cane(e, 0) == red for e in leds]

        assert 0.25 < share < 0.5
        assert sum(colors) / len(colors) == pytest.approx(share, abs=0.05)

    def test_bands_go_around_the_axis_at_one_height(self, cane):
        leds = sorted(
            (e for e in effect_leds(_tree(strands=8)) if 0.4 < e.h < 0.45), key=lambda e: e.theta
        )
        red = cane.__globals__["RED"]
        colors = [cane(e, 0) == red for e in leds]

        # phase * STRIPES spans STRIPES over a turn, so STRIPES bands fit around the axis.
        phases = [self._phase(cane, e) for e in leds]
        assert max(phases) - min(phases) > 0.9  # The LEDs go most of the way round.
        assert any(colors) and not all(colors)

    def test_rotates_a_full_turn_in_one_period(self, cane):
        led = effect_leds(_tree())[25]
        period = 1 / cane.__globals__["REVOLUTIONS_PER_SECOND"]

        assert cane(led, 0.0) == cane(led, period)

    def test_turns_rather_than_blinking(self, cane):
        # A quarter turn in, the pattern has moved: the color at one LED is what the LED a
        # quarter turn left had at rest, if the tree has one at that height.
        leds = effect_leds(_tree(strands=8))
        period = 1 / cane.__globals__["REVOLUTIONS_PER_SECOND"]
        led = leds[25]
        left = min(
            (e for e in leds if e is not led and abs(e.h - led.h) < 0.03),
            key=lambda e: abs((e.theta - led.theta) % (2 * math.pi) - math.pi / 2),
        )
        assert abs((left.theta - led.theta) % (2 * math.pi) - math.pi / 2) < 0.1

        assert cane(led, period / 4) == cane(left, 0.0)


class TestFireworks:
    @pytest.fixture
    def fireworks(self):
        return load(EXAMPLES / "fireworks.py")

    def test_lights_part_of_the_tree_at_a_time(self, fireworks):
        leds = effect_leds(_tree(strands=8))
        for t in (0.5, 3.1, 7.7):
            lit = _lit(fireworks, leds, t)
            assert 0 < len(lit) < len(leds), t

    def test_the_shell_grows_out_from_the_burst(self, fireworks):
        glow, radius = fireworks.__globals__["_glow"], fireworks.__globals__["_radius"]
        center, _ = fireworks.__globals__["_burst"](3)
        leds = effect_leds(_tree(strands=8))

        def brightest_distance(age):
            led = max(leds, key=lambda e: glow(e, 3, age)[0])
            return math.dist((led.nx, led.ny, led.nz), center)

        width = fireworks.__globals__["WIDTH"]
        for age in (0.3, 0.9):
            assert brightest_distance(age) == pytest.approx(radius(age), abs=width)
        assert radius(0.3) < radius(0.9)

    def test_a_burst_fades_out_by_the_end_of_its_life(self, fireworks):
        glow, life = fireworks.__globals__["_glow"], fireworks.__globals__["LIFE"]
        leds = effect_leds(_tree(strands=8))

        assert max(sum(glow(e, 3, life - 0.01)) for e in leds) < 0.001
        assert all(glow(e, 3, life) == (0.0, 0.0) for e in leds)

    def test_the_same_moment_looks_the_same(self, fireworks):
        leds = effect_leds(_tree(strands=8))
        one = render(fireworks, leds, 5.3, Path("fireworks.py"))
        again = render(fireworks, leds, 5.3, Path("fireworks.py"))

        assert one == again


class TestSun:
    @pytest.fixture
    def sun(self):
        return load(EXAMPLES / "sun.py")

    @staticmethod
    def _toward(leds, theta):
        """The LED at mid-height nearest the angle `theta` around the axis."""
        band = [e for e in leds if 0.3 < e.h < 0.5]
        return min(band, key=lambda e: abs((e.theta - theta + math.pi) % (2 * math.pi) - math.pi))

    def test_the_side_facing_the_sun_is_lit_and_the_far_side_dark(self, sun):
        leds = effect_leds(_tree(strands=8))
        near, far = self._toward(leds, 0.0), self._toward(leds, math.pi)

        assert sun(near, 0.0) > sun(far, 0.0)
        assert sun(far, 0.0) == sun.__globals__["NIGHT"]

    def test_the_lit_side_turns_with_the_sun(self, sun):
        leds = effect_leds(_tree(strands=8))
        quarter = sun.__globals__["SECONDS_PER_ORBIT"] / 4
        facing = sun.__globals__["facing"]

        brightest = max(leds, key=lambda e: facing(e, quarter))

        assert brightest.theta == pytest.approx(math.pi / 2, abs=0.3)

    def test_an_orbit_comes_back_around(self, sun):
        led = effect_leds(_tree())[25]
        orbit = sun.__globals__["SECONDS_PER_ORBIT"]

        assert sun(led, 1.0) == pytest.approx(sun(led, 1.0 + orbit))


class TestDrift:
    @pytest.fixture
    def drift(self):
        return load(EXAMPLES / "drift.py")

    def test_part_of_the_tree_glows(self, drift):
        leds = effect_leds(_tree(strands=8))
        background = drift.__globals__["BACKGROUND"]
        frames = [render(drift, leds, t, Path("drift.py")) for t in range(0, 60, 5)]
        glowing = [
            sum(tuple(f[3 * i : 3 * i + 3]) != background for i in range(len(leds))) / len(leds)
            for f in frames
        ]

        assert 0.1 < sum(glowing) / len(glowing) < 0.7

    def test_leds_close_in_the_room_match_wherever_they_are_on_the_string(self, drift):
        leds = effect_leds(_tree(strands=8))

        def gap(a, b):
            return sum(abs(x - y) for x, y in zip(drift(a, 3.0), drift(b, 3.0), strict=True))

        def apart(a, b):
            return math.dist((a.nx, a.ny, a.nz), (b.nx, b.ny, b.nz))

        pairs = [(a, b) for a in leds for b in leds if abs(a.index - b.index) > 50]
        near = [gap(a, b) for a, b in pairs if apart(a, b) < 0.1]
        far = [gap(a, b) for a, b in pairs if apart(a, b) > 1.0]

        assert near and far
        assert sum(near) / len(near) < sum(far) / len(far) / 2

    def test_drifts_over_time(self, drift):
        leds = effect_leds(_tree(strands=8))

        assert render(drift, leds, 0.0, Path("drift.py")) != render(
            drift, leds, 10.0, Path("drift.py")
        )


class TestFire:
    @pytest.fixture
    def fire(self):
        return load(EXAMPLES / "fire.py")

    def test_hot_at_the_base_and_guttering_at_the_top(self, fire):
        heat = fire.__globals__["heat"]
        leds = effect_leds(_tree(strands=8))
        times = [t / 2 for t in range(40)]

        def mean_heat(band):
            return sum(heat(e, t) for t in times for e in band) / len(times) / len(band)

        bottom = mean_heat([e for e in leds if e.h < 0.25])
        top = mean_heat([e for e in leds if e.h > 0.75])

        assert bottom > 0.4
        assert top < 0.15

    def test_flames_climb(self, fire):
        # Hold h fixed so the cooling is the same, and move only through the noise: what's
        # at a point now is higher up a moment later, and drifted with the swirl.
        heat = fire.__globals__["heat"]
        scale, stretch = fire.__globals__["SCALE"], fire.__globals__["STRETCH"]
        rise, swirl = fire.__globals__["RISE"], fire.__globals__["SWIRL"]
        dt = 0.3
        here = effect_leds(_tree())[10]
        later = dataclasses.replace(
            here, nx=here.nx - swirl * dt / scale, ny=here.ny + rise * dt / (scale * stretch)
        )

        assert heat(later, 2.0 + dt) == pytest.approx(heat(here, 2.0))
        assert heat(later, 2.0 + dt) != pytest.approx(heat(here, 2.0 + dt))

    def test_cold_is_black_and_hot_is_yellow_white(self, fire):
        palette = fire.__globals__["palette"]
        r, g, b = palette(1.0)

        assert palette(0.0) == (0, 0, 0)
        assert r == g == 255 and 0 < b < 255


class TestFill:
    @pytest.fixture
    def fill(self):
        return load(EXAMPLES / "fill.py")

    @staticmethod
    def _wet(fill, leds, t):
        depth = fill.__globals__["depth"]
        return {e.index for e in leds if depth(e, t) > 0}

    def test_goes_dark_when_empty(self, fill):
        g = fill.__globals__
        leds = effect_leds(_tree(strands=8))
        empty = g["CYCLE"] - g["EMPTY"] / 2

        assert self._wet(fill, leds, empty) == set()
        assert all(fill(e, empty) == pytest.approx(g["AIR"], abs=0.5) for e in leds)

    def test_holds_full_and_froths_only_while_it_holds(self, fill):
        g = fill.__globals__
        start, end = g["FILL"], g["FILL"] + g["FULL"]
        holding = [start + g["FULL"] * k / 10 for k in range(11)]

        assert all(g["level"](t) == g["HIGH"] for t in holding)
        assert g["froth"]((start + end) / 2) == 1.0
        assert g["froth"](start - 0.5) == g["froth"](end + 0.5) == 0.0

    def test_turns_back_with_the_waterline_still_on_the_tree(self, fill):
        # At its fullest, the surface reaches the far end and turns, rather than clearing the
        # tree and leaving all water and no waterline.
        g = fill.__globals__
        leds = effect_leds(_tree(strands=8))
        fullest = g["FILL"]
        depths = [g["depth"](e, fullest) for e in leds]

        assert sum(d > 0 for d in depths) > 0.9 * len(leds)
        assert any(abs(d) < g["FOAM"] for d in depths)

    @pytest.mark.parametrize("from_top", [True, False])
    def test_fills_from_the_chosen_end(self, fill, from_top):
        fill.__globals__["FROM_TOP"] = from_top
        leds = effect_leds(_tree(strands=8))
        halfway = fill.__globals__["FILL"] / 2
        wet = self._wet(fill, leds, halfway)
        dry = {e.index for e in leds} - wet
        # Distance from the end the fill starts at.
        along = {e.index: 1 - e.h if from_top else e.h for e in leds}

        assert wet and dry
        # The slosh and waves roughen the surface, so wet and dry overlap only within reach.
        reach = 2 * (fill.__globals__["SLOSH"] + fill.__globals__["WAVES"])
        assert max(along[i] for i in wet) < min(along[i] for i in dry) + reach

    def test_the_waterline_rolls_around_the_tree(self, fill):
        # At one height and time, the waves put some LEDs behind the surface and some past
        # it, where a flat surface would put them all on one side.
        g = fill.__globals__
        g["SLOSH"] = 0.0
        leds = [e for e in effect_leds(_tree(strands=8)) if 0.45 < e.h < 0.55]
        t = next(t / 10 for t in range(int(g["FILL"] * 10)) if abs(g["level"](t / 10) - 0.5) < 0.02)
        sides = {g["depth"](e, t) > 0 for e in leds}

        assert sides == {True, False}

    def test_rises_then_drains(self, fill):
        g = fill.__globals__
        level = g["level"]
        filling = [level(g["FILL"] * s / 10) for s in range(11)]
        draining = [level(g["FILL"] + g["DRAIN"] * s / 10) for s in range(11)]

        assert filling == sorted(filling)
        assert draining == sorted(draining, reverse=True)
        assert level(g["CYCLE"]) == level(0.0)


class TestFireflies:
    @pytest.fixture
    def fireflies(self):
        return load(EXAMPLES / "fireflies.py")

    def test_a_firefly_glows_brightest_where_it_is(self, fireflies):
        g = fireflies.__globals__
        leds = effect_leds(_tree(strands=8))
        t = next(t / 10 for t in range(200) if g["_position"](0, t / 10)[2] > 0.9)
        theta, ny, _ = g["_position"](0, t)

        brightest = max(leds, key=lambda e: g["_glow"](e, theta, ny))
        gap = abs((brightest.theta - theta + math.pi) % (2 * math.pi) - math.pi)

        assert gap < 0.5
        assert brightest.ny == pytest.approx(ny, abs=g["GLOW"])

    def test_each_firefly_blinks_on_and_off(self, fireflies):
        position = fireflies.__globals__["_position"]
        times = [t / 10 for t in range(100)]

        for i in range(fireflies.__globals__["COUNT"]):
            lit = [position(i, t)[2] for t in times]
            assert min(lit) == 0.0 and max(lit) > 0.9, i

    def test_fireflies_stay_on_the_tree(self, fireflies):
        g = fireflies.__globals__
        heights = [g["_position"](i, t / 4)[1] for i in range(g["COUNT"]) for t in range(400)]

        assert all(abs(ny) <= g["HEIGHT"] for ny in heights)
        assert max(heights) - min(heights) > g["HEIGHT"]

    def test_lights_a_few_leds_at_a_time(self, fireflies):
        leds = effect_leds(_tree(strands=8))
        frames = [render(fireflies, leds, t / 2, Path("fireflies.py")) for t in range(20)]
        bright = [sum(max(f[3 * i : 3 * i + 3]) > 80 for i in range(len(leds))) for f in frames]

        assert max(bright) > 0
        assert sum(bright) / len(bright) < len(leds) / 4


class TestSnow:
    @pytest.fixture
    def snow(self):
        return load(EXAMPLES / "snow.py")

    def test_flakes_fall_from_above_the_tree_to_below_it(self, snow):
        g = snow.__globals__
        for i in range(g["COUNT"]):
            fall, _, _ = g["_flake"](i)
            heights = [g["_position"](i, fall * k / 50)[1] for k in range(51)]
            drops = [a - b for a, b in itertools.pairwise(heights)]

            # Over one fall's time, the flake falls steadily but for one jump back to the top.
            assert sum(d < 0 for d in drops) <= 1, i
            assert max(heights) <= g["TOP"] and min(heights) >= g["BOTTOM"]

    def test_each_fall_starts_somewhere_new(self, snow):
        g = snow.__globals__
        fall, sway, start = g["_flake"](0)

        def base_angle(t):
            theta, _ = g["_position"](0, t)
            return theta - g["SWAY"] * math.sin(2 * math.pi * t / sway)

        # Midway through five falls in a row, with the sway taken out.
        angles = [base_angle((k + 0.5 - start) * fall) for k in range(1, 6)]

        assert len({round(a, 6) for a in angles}) == 5

    def test_lights_a_few_leds_at_a_time(self, snow):
        leds = effect_leds(_tree(strands=8))
        frames = [render(snow, leds, t / 2, Path("snow.py")) for t in range(20)]
        bright = [sum(max(f[3 * i : 3 * i + 3]) > 80 for i in range(len(leds))) for f in frames]

        assert min(bright) > 0
        assert sum(bright) / len(bright) < len(leds) / 4


class TestRipples:
    @pytest.fixture
    def ripples(self):
        return load(EXAMPLES / "ripples.py")

    def test_crests_ring_out_from_a_source(self, ripples):
        g = ripples.__globals__
        crest, wavelength, frequency = g["crest"], g["WAVELENGTH"], g["FREQUENCY"]
        fade = g["FADE"]

        # A crest sits at every whole wavelength at t = 0, and a moment later it's farther out.
        d = 2 * wavelength
        dt = 0.1
        assert crest(d, 0.0) == pytest.approx(math.exp(-d / fade))
        assert crest(d + wavelength / 2, 0.0) == pytest.approx(0.0)
        moved = d + wavelength * frequency * dt
        assert crest(moved, dt) == pytest.approx(math.exp(-moved / fade))

    def test_crossing_crests_add_toward_white(self, ripples):
        g = ripples.__globals__
        leds = effect_leds(_tree(strands=8))
        frames = [render(ripples, leds, t / 2, Path("ripples.py")) for t in range(20)]
        white = sum(min(f[3 * i : 3 * i + 3]) > 80 for f in frames for i in range(len(leds)))
        lit = sum(max(f[3 * i : 3 * i + 3]) > 80 for f in frames for i in range(len(leds)))

        assert len(g["SOURCES"]) == 2
        assert 0 < white < lit < len(frames) * len(leds) / 2

    def test_sources_drift_but_stay_inside(self, ripples):
        g = ripples.__globals__
        across, up = g["REACH"]
        positions = [g["sources"](t * 1.0) for t in range(120)]

        for x, y, z in (p for frame in positions for p in frame):
            assert abs(x) <= across and abs(y) <= up and abs(z) <= across
        assert positions[0] != positions[-1]


class TestRing:
    @pytest.fixture
    def ring(self):
        return load(EXAMPLES / "ring.py")

    @staticmethod
    def _lit(ring, leds, t):
        half = (ring.__globals__["RING"][0] + ring.__globals__["BACKGROUND"][0]) / 2
        return [led for led in leds if ring(led, t)[0] > half]

    def test_an_led_on_the_plane_glows_fully(self, ring):
        led = dataclasses.replace(effect_leds(_tree())[0], nx=0.0, ny=0.0, nz=0.0)

        assert ring(led, 1.3) == pytest.approx(ring.__globals__["RING"])

    @pytest.fixture
    def upright(self, ring, monkeypatch):
        monkeypatch.setitem(ring.__globals__, "axis", lambda t: (0.0, 1.0, 0.0))
        return ring

    def test_lights_a_band_all_the_way_around(self, upright):
        ring = upright
        leds = effect_leds(_tree(strands=8))

        lit = self._lit(ring, leds, 0.0)

        assert 0 < len(lit) < len(leds) / 4
        quadrants = {int((led.theta + math.pi) // (math.pi / 2)) % 4 for led in lit}
        assert quadrants == {0, 1, 2, 3}

    def test_the_high_side_circles_the_tree(self, upright):
        ring = upright
        leds = effect_leds(_tree(strands=8))
        turn = ring.__globals__["SECONDS_PER_TURN"]

        def front_minus_back(t):
            lit = self._lit(ring, leds, t)
            front = [led.ny for led in lit if math.cos(led.theta) > 0.7]
            back = [led.ny for led in lit if math.cos(led.theta) < -0.7]
            return sum(front) / len(front) - sum(back) / len(back)

        assert front_minus_back(0.0) * front_minus_back(turn / 2) < 0
        assert front_minus_back(0.0) == pytest.approx(front_minus_back(turn))

    def test_the_axis_drifts_but_stays_near_upright(self, ring):
        g = ring.__globals__
        axes = [g["axis"](t * 1.0) for t in range(600)]
        # Each horizontal part reaches tan(REACH), so a diagonal leans a little further.
        steepest = math.atan(math.tan(g["REACH"]) * math.sqrt(2))

        for a in axes:
            assert math.hypot(*a) == pytest.approx(1.0)
            assert math.acos(a[1]) <= steepest + 1e-9
        assert max(math.acos(a[1]) for a in axes) > g["REACH"] / 2

    def test_the_ring_leans_tilt_from_square_to_the_axis(self, ring):
        g = ring.__globals__
        for t in (0.0, 1.7, 40.0, 333.3):
            n, a = g["normal"](t), g["axis"](t)
            assert math.hypot(*n) == pytest.approx(1.0)
            assert sum(x * y for x, y in zip(n, a, strict=True)) == pytest.approx(
                math.cos(g["TILT"])
            )

    def test_the_ring_moves_smoothly_as_the_axis_drifts(self, ring):
        normal = ring.__globals__["normal"]
        steps = [normal(t / 30) for t in range(30 * 120)]

        assert max(math.dist(a, b) for a, b in itertools.pairwise(steps)) < 0.05


class TestHeart:
    @pytest.fixture
    def heart(self):
        return load(EXAMPLES / "heart.py")

    def test_the_outline_is_a_heart(self, heart):
        g = heart.__globals__
        (cx, cy), size = g["CENTER"], g["SIZE"]

        def at(x, y):
            return g["inside"](cx + x * size, cy + y * size, size)

        assert at(0.0, 0.0)  # The middle.
        assert at(0.6, 1.1) and at(-0.6, 1.1)  # Both lobes.
        assert not at(0.0, 1.05)  # The cleft between them.
        assert at(0.0, -0.95) and not at(0.0, -1.05)  # The point at the bottom.

    def test_beats_lub_dub(self, heart):
        g = heart.__globals__
        beat = g["BEAT_SECONDS"]
        at, _ = g["DUB"]
        lub, dub, rest = g["pulse"](0.0), g["pulse"](at * beat), g["pulse"](0.6 * beat)

        assert lub > dub > rest
        assert rest < 0.01
        assert g["pulse"](beat) == pytest.approx(lub)

    def test_swells_on_the_beat(self, heart):
        # Just past the heart's edge at rest, an LED lights on the lub.
        g = heart.__globals__
        (cx, cy), size = g["CENTER"], g["SIZE"]
        edge = dataclasses.replace(effect_leds(_tree())[0], nx=cx, ny=cy - 1.05 * size, theta=0.0)

        assert heart(edge, 0.6 * g["BEAT_SECONDS"]) == g["BACKGROUND"]
        assert heart(edge, 0.0) != g["BACKGROUND"]

    def test_only_the_front_shows_the_heart(self, heart):
        g = heart.__globals__
        cx, cy = g["CENTER"]
        front, back = (
            dataclasses.replace(effect_leds(_tree())[0], nx=cx, ny=cy, theta=theta)
            for theta in (0.0, math.pi)
        )

        assert heart(back, 0.0) == g["BACKGROUND"]
        assert heart(front, 0.0)[0] > 200


class TestShuffle:
    @pytest.fixture
    def shuffle(self):
        return load(EXAMPLES / "shuffle.py")

    def test_plays_every_other_example(self, shuffle):
        playlist = set(shuffle.__globals__["PLAYLIST"])
        others = {p.stem for p in EXAMPLES.glob("*.py")} - {"shuffle"}

        assert playlist == others

    def test_deals_the_whole_playlist_without_repeating_one_back_to_back(self, shuffle):
        g = shuffle.__globals__
        dwell, playlist = g["DWELL"], g["PLAYLIST"]
        names = [g["playing"]((k + 0.5) * dwell)[0] for k in range(len(playlist) * 30)]

        assert set(names[: len(playlist)]) == set(playlist)
        assert all(a != b for a, b in itertools.pairwise(names))

    def test_reaches_far_into_a_long_run(self, shuffle):
        # A week in, it still knows what's playing.
        assert shuffle.__globals__["playing"](7 * 24 * 3600.0)[0]

    def test_starts_each_effect_from_its_beginning_after_fading_in(self, shuffle):
        g = shuffle.__globals__
        led = effect_leds(_tree(strands=8))[30]
        t = 3 * g["DWELL"] + g["FADE"] + 1.5
        name, start, _ = g["playing"](t)

        assert shuffle(led, t) == g["EFFECTS"][name](led, t - start)

    def test_crossfades_from_the_last_effect(self, shuffle):
        g = shuffle.__globals__
        leds = effect_leds(_tree(strands=8))
        start = 3 * g["DWELL"]
        name, _, previous = g["playing"](start + g["FADE"] / 2)
        now, before = g["EFFECTS"][name], g["EFFECTS"][previous]

        for led in leds:
            mixed = shuffle(led, start + g["FADE"] / 2)
            new = now(led, g["FADE"] / 2)
            old = before(led, g["FADE"] / 2 + g["DWELL"])
            assert mixed == pytest.approx(tuple((a + b) / 2 for a, b in zip(old, new, strict=True)))

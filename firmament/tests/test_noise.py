import random

import pytest

from firmament.noise import noise

_rng = random.Random(0)
POINTS = [tuple(_rng.uniform(-50, 50) for _ in range(3)) for _ in range(200)]


@pytest.mark.parametrize("octaves", [1, 3])
def test_stays_between_zero_and_one(octaves):
    values = [noise(*p, octaves=octaves) for p in POINTS]

    assert all(0 <= v <= 1 for v in values)


def test_varies_from_place_to_place():
    values = [noise(*p) for p in POINTS]

    assert max(values) - min(values) > 0.5


def test_nearby_points_get_nearby_values():
    # The noise's slope is at most a few units per unit, so a 0.001 step moves it little.
    for x, y, z in POINTS:
        assert noise(x, y, z, octaves=3) == pytest.approx(
            noise(x + 0.001, y - 0.001, z + 0.001, octaves=3), abs=0.01
        )


def test_is_smooth_across_lattice_planes():
    # The lattice values are blended at the integers; the field shouldn't jump there.
    below = noise(2.9999, 0.5, 0.5)
    above = noise(3.0001, 0.5, 0.5)

    assert below == pytest.approx(above, abs=0.001)


def test_the_same_point_and_seed_give_the_same_value():
    assert noise(1.3, -2.7, 0.4, seed=7) == noise(1.3, -2.7, 0.4, seed=7)


def test_seeds_give_different_fields():
    differ = [noise(*p, seed=0) != noise(*p, seed=1) for p in POINTS]

    assert all(differ)

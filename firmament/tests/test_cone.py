import math

import numpy as np
import pytest

from firmament.cone import MIN_POINTS, Cone, NotACone

HEIGHT = 2.0
BASE_RADIUS = 0.6
AXIS = (0.1, -0.2)


def _on_cone(
    n: int, *, height: float = HEIGHT, base_radius: float = BASE_RADIUS, arc=(0.0, 2 * math.pi)
) -> np.ndarray:
    """Points uniform over a cone's surface, within an arc of angles around its axis."""
    rng = np.random.default_rng(seed=hash((n, height, base_radius, arc)) & 0xFFFFFFFF)
    theta = rng.uniform(*arc, n)
    y = rng.uniform(0, height, n)
    r = base_radius * (1 - y / height)
    return np.column_stack([AXIS[0] + r * np.sin(theta), y, AXIS[1] + r * np.cos(theta)])


def test_fit_recovers_a_cone():
    points = _on_cone(400)

    cone = Cone.fit(points)

    # The axis is the mean of four band circles, each fit through about 100 points spread over
    # a range of radii, so it lands within a few millimeters; the slope and apex don't average.
    assert cone.axis_x == pytest.approx(AXIS[0], abs=0.01)
    assert cone.axis_z == pytest.approx(AXIS[1], abs=0.01)
    assert cone.apex_y == pytest.approx(HEIGHT, abs=1e-3)
    assert cone.slope == pytest.approx(BASE_RADIUS / HEIGHT, abs=1e-3)


def test_fit_gets_closer_with_more_points():
    near = Cone.fit(_on_cone(4000))
    far = Cone.fit(_on_cone(400))

    assert abs(near.axis_x - AXIS[0]) < abs(far.axis_x - AXIS[0])


def test_fit_is_stable_under_noise():
    rng = np.random.default_rng(1)
    points = _on_cone(400) + rng.normal(0, 0.02, (400, 3))

    cone = Cone.fit(points)

    assert cone.axis_x == pytest.approx(AXIS[0], abs=0.03)
    assert cone.axis_z == pytest.approx(AXIS[1], abs=0.03)
    assert cone.apex_y == pytest.approx(HEIGHT, abs=0.1)
    assert cone.slope == pytest.approx(BASE_RADIUS / HEIGHT, abs=0.03)


def test_fit_holds_on_the_front_arc_of_a_cone():
    # The capture covers the front of a corner, so the LEDs wrap roughly half the cone.
    points = _on_cone(400, arc=(-math.pi / 2, math.pi / 2))

    cone = Cone.fit(points)

    assert cone.axis_z == pytest.approx(AXIS[1], abs=0.08)
    assert cone.apex_y == pytest.approx(HEIGHT, abs=0.15)
    assert cone.slope == pytest.approx(BASE_RADIUS / HEIGHT, abs=0.05)


def test_snap_keeps_height_and_angle_and_takes_the_cone_radius():
    cone = Cone(axis_x=0.0, axis_z=0.0, apex_y=2.0, slope=0.3)
    # A chord from the front of the cone to its back, 1 m off the axis at y=0.5.
    points = np.array([[0.0, 0.5, 1.0], [0.0, 0.5, 0.0], [0.0, 0.5, -1.0]])

    snapped = cone.snap(points)

    np.testing.assert_allclose(snapped[:, 1], [0.5, 0.5, 0.5])
    np.testing.assert_allclose(snapped[0], [0.0, 0.5, 0.45], atol=1e-12)
    np.testing.assert_allclose(snapped[1], [0.0, 0.5, 0.45], atol=1e-12)
    np.testing.assert_allclose(snapped[2], [0.0, 0.5, -0.45], atol=1e-12)
    assert all(np.linalg.norm(p[[0, 2]]) == pytest.approx(0.45) for p in snapped)


def test_snap_moves_a_hidden_run_from_the_chord_onto_the_surface():
    # A strand passes behind the tree between two placed LEDs on the front, 240° of the way
    # around the cone; the straight line between them cuts through the middle of the tree.
    cone = Cone.fit(_on_cone(400))
    radius = cone.radius(0.0)
    theta = np.linspace(-2 * math.pi / 3, 2 * math.pi / 3, 2)
    anchors = np.array(
        [
            [cone.axis_x + radius * math.sin(t), 0.0, cone.axis_z + radius * math.cos(t)]
            for t in theta
        ]
    )
    chord = anchors[0] + (anchors[1] - anchors[0]) * np.linspace(0, 1, 8)[1:-1, None]
    # The chord passes within half the surface radius of the axis, well inside the tree.
    inside = np.hypot(chord[:, 0] - cone.axis_x, chord[:, 2] - cone.axis_z)
    assert inside.min() < 0.6 * radius

    snapped = cone.snap(chord)

    r = np.hypot(snapped[:, 0] - cone.axis_x, snapped[:, 2] - cone.axis_z)
    np.testing.assert_allclose(r, radius, atol=1e-9)
    np.testing.assert_allclose(snapped[:, 1], 0.0, atol=1e-12)


def test_snap_keeps_a_point_already_on_the_surface():
    cone = Cone(axis_x=0.0, axis_z=0.0, apex_y=2.0, slope=0.3)
    r = 0.3 * (2.0 - 0.5)
    on = np.array([[r * math.sin(1.1), 0.5, r * math.cos(1.1)]])

    np.testing.assert_allclose(cone.snap(on), on, atol=1e-12)


def test_theta_is_clockwise_seen_from_above_the_apex():
    cone = Cone(axis_x=0.5, axis_z=-0.5, apex_y=2.0, slope=0.3)
    # In the start view x is right and z is back toward the camera; seen from above, +z is the
    # bottom of the page, so +x from +z is a clockwise quarter turn.
    points = np.array([[0.5, 0.0, 0.5], [1.0, 0.0, -0.5], [0.5, 0.0, -1.5], [0.0, 0.0, -0.5]])

    theta = cone.theta(points)

    np.testing.assert_allclose(theta, [0.0, math.pi / 2, math.pi, -math.pi / 2], atol=1e-12)


@pytest.mark.parametrize("n", [0, 3, MIN_POINTS - 1])
def test_fit_raises_on_too_few_points(n):
    with pytest.raises(NotACone, match=f"{n} points"):
        Cone.fit(_on_cone(n))


def test_fit_raises_on_points_on_a_line():
    line = np.column_stack([np.linspace(-1, 1, 50), np.linspace(0, 2, 50), np.zeros(50)])

    with pytest.raises(NotACone, match="lie on a line"):
        Cone.fit(line)


def test_fit_raises_on_a_flat_strand():
    strand = np.column_stack([np.linspace(-1, 1, 50), np.zeros(50) + 0.5, np.zeros(50)])

    with pytest.raises(NotACone, match="lie on a line"):
        Cone.fit(strand)


def test_fit_raises_on_a_cylinder():
    rng = np.random.default_rng(2)
    t = rng.uniform(0, 2 * math.pi, 400)
    cylinder = np.column_stack([0.5 * np.sin(t), rng.uniform(0, 2, 400), 0.5 * np.cos(t)])

    with pytest.raises(NotACone, match="cylinder"):
        Cone.fit(cylinder)


def test_fit_raises_on_a_sphere():
    # On a circle in every band and its axis doesn't move, so only the slope catches it.
    rng = np.random.default_rng(3)
    t, u = rng.uniform(0, 2 * math.pi, 400), rng.uniform(-1, 1, 400)
    sphere = np.column_stack([np.sqrt(1 - u**2) * np.sin(t), u, np.sqrt(1 - u**2) * np.cos(t)])

    with pytest.raises(NotACone, match="cylinder"):
        Cone.fit(sphere)


def test_fit_raises_on_random_scatter():
    rng = np.random.default_rng(4)

    with pytest.raises(NotACone, match="cylinder"):
        Cone.fit(rng.uniform(-1, 1, (400, 3)))


def test_fit_raises_on_a_narrow_arc():
    # The design's open question: a circle fit through a narrow arc slides along its bisector,
    # and 90 degrees of a cone slides enough to show in the axis. 150 degrees holds.
    with pytest.raises(NotACone, match="axis moves"):
        Cone.fit(_on_cone(400, arc=(-math.pi / 4, math.pi / 4)))

    cone = Cone.fit(_on_cone(400, arc=(-5 * math.pi / 6, 5 * math.pi / 6)))

    assert cone.axis_z == pytest.approx(AXIS[1], abs=0.05)


def test_fit_raises_on_a_tilted_cone():
    tilt = math.radians(15)
    rotation = np.array(
        [[1, 0, 0], [0, math.cos(tilt), -math.sin(tilt)], [0, math.sin(tilt), math.cos(tilt)]]
    )

    with pytest.raises(NotACone, match="axis moves"):
        Cone.fit(_on_cone(400) @ rotation)


def test_fit_raises_on_points_too_far_off_the_surface():
    # A cone squashed to an ellipse: the axis holds still, so the radial residual catches it.
    points = _on_cone(400)
    points[:, 0] = AXIS[0] + 2.5 * (points[:, 0] - AXIS[0])

    with pytest.raises(NotACone, match="from the cone's surface"):
        Cone.fit(points)


def test_fit_raises_on_points_noisier_than_a_tree():
    rng = np.random.default_rng(5)

    with pytest.raises(NotACone, match="from the cone's surface"):
        Cone.fit(_on_cone(400) + rng.normal(0, 0.10, (400, 3)))


def test_fit_rejects_a_malformed_array():
    with pytest.raises(ValueError, match=r"\(n, 3\)"):
        Cone.fit(np.zeros((10, 2)))


def test_str_names_the_axis_apex_and_radius():
    cone = Cone(axis_x=0.125, axis_z=-2.147, apex_y=1.111, slope=0.2)

    assert str(cone) == (
        "cone with axis through (0.12, -2.15), apex at y=1.11, radius 0.20 m one meter "
        "below the apex"
    )


def test_fit_holds_on_a_tree_like_the_real_capture():
    # The first tree capture: a 0.2 slope cone from y=-1.26 to 0.77 whose LEDs sit about 5 cm
    # off a clean surface, seen over the front 220 degrees. Its axis spread is 5% of its base
    # radius and its radial residual 21% of its mean radius, both inside the limits.
    rng = np.random.default_rng(6)
    theta = rng.uniform(-11 * math.pi / 18, 11 * math.pi / 18, 214)
    y = rng.uniform(-1.26, 0.77, 214)
    r = 0.2 * (1.11 - y)
    points = np.column_stack([AXIS[0] + r * np.sin(theta), y, AXIS[1] + r * np.cos(theta)])
    points += rng.normal(0, 0.05, points.shape)

    cone = Cone.fit(points)

    assert cone.axis_x == pytest.approx(AXIS[0], abs=0.05)
    assert cone.axis_z == pytest.approx(AXIS[1], abs=0.08)
    assert cone.slope == pytest.approx(0.2, abs=0.04)
    assert cone.apex_y == pytest.approx(1.11, abs=0.2)

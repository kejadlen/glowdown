import math

import numpy as np
import pytest

from firmament.codes import bit, code
from firmament.cone import Cone
from firmament.pattern import ALL_ON, SLOT_COUNT, SLOT_SECONDS
from firmament.positions import Led, read_leds, write_leds
from firmament.solve import (
    Capture,
    decode,
    find_suspects,
    fit_cone,
    interpolate,
    quaternion_rotation,
    read_odometry,
    read_reject,
    solve,
    start_view,
)

WIDTH, HEIGHT = 320, 240
FX, CX, CY = 200.0, 160.0, 120.0
DEPTH = 2.0
FPS = 30
# Camera to world for an upright camera looking down world -z, in OpenCV camera axes.
UPRIGHT = np.diag([1.0, -1.0, -1.0])


def _synthetic(led_count: int, hidden: set[int], cycles: int = 4) -> tuple[Capture, np.ndarray]:
    """A still camera watching LEDs in a row, 30 px apart, playing the ID pattern."""
    pixels = [(40 + 30 * i, 60 + 12 * i) for i in range(led_count)]
    truth = np.array(
        [UPRIGHT @ [(u - CX) / FX * DEPTH, (v - CY) / FX * DEPTH, DEPTH] for u, v in pixels]
    )
    n = int(cycles * SLOT_COUNT * SLOT_SECONDS * FPS)
    # Start partway into a cycle, as a real capture would.
    times = 100.0 + 0.4 + np.arange(n) / FPS
    frames = []
    for t in times:
        slot = int((t - 100.0) / SLOT_SECONDS) % SLOT_COUNT
        frame = np.zeros((HEIGHT, WIDTH), np.uint8)
        for i, (u, v) in enumerate(pixels):
            lit = slot == ALL_ON or (slot >= 2 and bit(i, slot - 2))
            if lit and i not in hidden:
                frame[v - 1 : v + 2, u - 1 : u + 2] = 255
        frames.append(frame)
    capture = Capture(
        times=times,
        rotations=np.repeat(UPRIGHT[None], n, axis=0),
        positions=np.zeros((n, 3)),
        intrinsics=np.tile([FX, FX, CX, CY], (n, 1)),
        frames=frames,
        depth=lambda _: np.full((HEIGHT // 4, WIDTH // 4), DEPTH),
    )
    return capture, truth


def test_solve_places_each_lit_led_where_it_is():
    capture, truth = _synthetic(8, hidden=set())

    solution = solve(capture, led_count=8, strand_length=50)

    assert solution.cycles == 4
    assert solution.slot_seconds == pytest.approx(SLOT_SECONDS, rel=0.05)
    # The capture ends during the last cycle, so only 3 decode.
    assert solution.rejects == 8
    assert all(led.views == 3 for led in solution.leds)
    placed = np.array([(led.x, led.y, led.z) for led in solution.leds])
    np.testing.assert_allclose(placed, truth, atol=0.01)


def test_solve_interpolates_a_hidden_led_along_the_strand():
    capture, truth = _synthetic(8, hidden={3})

    solution = solve(capture, led_count=8, strand_length=50)

    hidden = solution.leds[3]
    assert hidden.views == 0
    np.testing.assert_allclose((hidden.x, hidden.y, hidden.z), truth[3], atol=0.01)


def test_solve_rejects_a_capture_without_the_pattern():
    capture, _ = _synthetic(8, hidden=set(range(8)))

    with pytest.raises(ValueError, match="found 0 all-off slots"):
        solve(capture, led_count=8, strand_length=50)


def _levels(index: int, on: float = 250, off: float = 10) -> list[float]:
    word = code(index)
    return [on, off] + [on if word >> b & 1 else off for b in range(12)]


TABLE = {code(i): i for i in range(50)}


def test_decode_reads_each_leds_codeword():
    assert [decode(_levels(i), TABLE) for i in range(50)] == list(range(50))


@pytest.mark.parametrize(
    "level",
    [
        _levels(7, on=40, off=10),  # Too little contrast.
        [250, 10] + [250] * 6 + [200] + [10] * 5,  # 6th and 7th brightest too close.
        _levels(60),  # A codeword beyond the LED count.
    ],
)
def test_decode_rejects_unclear_readings(level):
    assert decode(level, TABLE) is None


def _known(*indices: int) -> dict[int, np.ndarray]:
    return {i: np.array([float(i), 0.0, 0.0]) for i in indices}


def test_interpolate_fills_between_and_past_known_leds():
    xyz, extrapolated = interpolate(_known(2, 4, 5), led_count=8)

    assert [p[0] for p in xyz] == pytest.approx(range(8))
    assert extrapolated == {0, 1, 6, 7}


def test_interpolate_anchors_across_a_strand_boundary():
    # LEDs 3 and 4 are hidden at the edge between two 4-LED strands. The string is continuous,
    # so LEDs 2 and 5 anchor them like any interior gap, and nothing is extrapolated.
    xyz, extrapolated = interpolate(_known(0, 1, 2, 5, 6, 7), led_count=8)

    assert [p[0] for p in xyz] == pytest.approx(range(8))
    assert extrapolated == set()


def test_interpolate_extrapolates_only_the_strings_two_ends():
    xyz, extrapolated = interpolate(_known(2, 3, 4), led_count=7)

    assert extrapolated == {0, 1, 5, 6}
    # Past the last known LED, the line through the two nearest known LEDs continues.
    assert xyz[5][0] == pytest.approx(5.0) and xyz[6][0] == pytest.approx(6.0)
    assert xyz[0][0] == pytest.approx(0.0) and xyz[1][0] == pytest.approx(1.0)


def test_interpolate_snaps_between_anchors_but_not_past_the_ends():
    cone = Cone(axis_x=0.0, axis_z=0.0, apex_y=2.0, slope=0.5)
    # Known LEDs on the cone's front at y=0, radius 1; LED 1 between them is a chord through
    # the interior, and LED 4 is past the end.
    known = {
        0: np.array([0.5, 0.0, math.sqrt(0.75)]),
        2: np.array([-0.5, 0.0, math.sqrt(0.75)]),
        3: np.array([0.0, 0.0, 1.0]),
    }

    xyz, extrapolated = interpolate(known, led_count=5, cone=cone)

    assert extrapolated == {4}
    assert math.hypot(xyz[1][0], xyz[1][2]) == pytest.approx(1.0)
    assert xyz[1][1] == pytest.approx(0.0)
    # LED 4 continues the line from LED 2 through LED 3, off the cone.
    np.testing.assert_allclose(xyz[4], [0.5, 0.0, 2.0 - math.sqrt(0.75)], atol=1e-9)


def test_quaternion_rotation_turns_about_y():
    half = math.radians(90) / 2
    rotation = quaternion_rotation(np.array([0, math.sin(half), 0, math.cos(half)]))

    np.testing.assert_allclose(rotation @ [1, 0, 0], [0, 0, -1], atol=1e-12)


def test_start_view_faces_the_first_camera():
    # A camera tilted down still gives a level view: z back toward it, y up.
    tilt = math.radians(30)
    tilted = UPRIGHT @ np.array(
        [[1, 0, 0], [0, math.cos(tilt), -math.sin(tilt)], [0, math.sin(tilt), math.cos(tilt)]]
    )

    np.testing.assert_allclose(start_view(tilted), np.eye(3), atol=1e-12)


def test_read_odometry_reads_stray_scanners_columns(tmp_path):
    path = tmp_path / "odometry.csv"
    path.write_text(
        "timestamp, frame, x, y, z, qx, qy, qz, qw, fx, fy, cx, cy, distortion_center_x\n"
        "10.5, 000000, 1, 2, 3, 0, 0, 0, 1, 1369.1, 1369.2, 965.5, 726.0, \n"
    )

    times, rotations, positions, intrinsics = read_odometry(path)

    assert times.tolist() == [10.5]
    np.testing.assert_allclose(rotations[0], np.eye(3))
    assert positions.tolist() == [[1, 2, 3]]
    assert intrinsics.tolist() == [[1369.1, 1369.2, 965.5, 726.0]]


@pytest.mark.parametrize(
    ("text", "match"),
    [
        ("timestamp, x, y\n", "expected the columns"),
        ("timestamp, x, y, z, qx, qy, qz, qw, fx, fy, cx, cy\n", "no frames"),
        ("timestamp, x, y, z, qx, qy, qz, qw, fx, fy, cx, cy\n1, 2\n", "line 2: expected numbers"),
    ],
)
def test_read_odometry_rejects_malformed_files(tmp_path, text, match):
    path = tmp_path / "odometry.csv"
    path.write_text(text)

    with pytest.raises(ValueError, match=match):
        read_odometry(path)


def test_write_leds_round_trips(tmp_path):
    leds = [Led(0, 0.1234, -0.5, 2.0, 3, False, False), Led(1, 1.0, 0.0, -1.25, 0, False, False)]
    path = tmp_path / "leds.csv"

    write_leds(path, leds)

    assert read_leds(path) == (leds, None)


def test_find_suspects_drops_a_led_far_from_both_neighbors():
    placed = {0: np.zeros(3), 1: np.array([0.1, 0, 0]), 2: np.array([0.2, 0, 0])}
    placed[3] = np.array([1.2, 0, 0])  # 1 m from 2 and from 4
    placed[4] = np.array([0.4, 0, 0])

    assert find_suspects(placed, led_count=8, strand_length=8) == {3}


def test_find_suspects_keeps_a_led_far_from_one_neighbor_only():
    # The bad partner of the pair at LED 80 in the tree capture: 0.77 m from 82, 0.34 m from 78.
    placed = {78: np.array([0.0, 0, 0]), 80: np.array([0.34, 0, 0]), 82: np.array([1.1, 0, 0])}

    assert find_suspects(placed, led_count=100, strand_length=50) == set()


def test_find_suspects_ignores_strand_ends_and_other_strands():
    # A strand's first and last placed LEDs have one neighbor each, so they can't be suspects.
    placed = {0: np.zeros(3), 1: np.array([1.0, 0, 0]), 2: np.array([2.0, 0, 0])}
    placed[50] = np.array([0.0, 5.0, 0])  # Alone on its strand.

    assert find_suspects(placed, led_count=100, strand_length=50) == {1}


def test_find_suspects_uses_only_same_strand_neighbors():
    # LED 49 is 0.9 m from 48 and 2 m from LED 0 of the next strand, but 0.1 m from its own
    # strand's LED 48, so the next strand's LEDs don't count.
    placed = {48: np.array([0.0, 0, 0]), 49: np.array([0.9, 0, 0])}
    placed[50] = np.array([2.9, 0, 0])

    assert find_suspects(placed, led_count=100, strand_length=50) == set()


def test_fit_cone_returns_none_when_the_leds_dont_form_one():
    assert fit_cone({0: np.zeros(3), 1: np.array([0.1, 0, 0]), 2: np.array([0.2, 0, 0])}) is None


CONE_HEIGHT = 1.6
CONE_BASE_RADIUS = 0.45
CONE_BOTTOM = -CONE_HEIGHT / 2
CONE_DISTANCE = 2.0  # The camera is this far in front of the cone's axis.
CONE_ROWS = 6  # Rings of LEDs over the lower 60% of the cone.
CONE_COLUMNS = 5  # LEDs per ring, across a 130 degree arc facing the camera.
CONE_LED_COUNT = CONE_ROWS * CONE_COLUMNS
CONE_WIDTH, CONE_HEIGHT_PX = 640, 480
CONE_FX = CONE_CX = 400.0
CONE_CY = 240.0


def _on_cone(index: int) -> np.ndarray:
    """LED `index` in world coordinates (y up, z back), on a ring around the cone.

    The strand climbs ring by ring, each ring crossing the front of the cone and the next
    crossing back, the way a strand wraps a tree.
    """
    row, column = divmod(index, CONE_COLUMNS)
    if row % 2:
        column = CONE_COLUMNS - 1 - column
    y = CONE_BOTTOM + 0.6 * CONE_HEIGHT * (row + 0.5) / CONE_ROWS
    r = CONE_BASE_RADIUS * (1 - (y - CONE_BOTTOM) / CONE_HEIGHT)
    theta = math.radians(-65 + 130 * column / (CONE_COLUMNS - 1))
    return np.array([r * math.sin(theta), y, -CONE_DISTANCE + r * math.cos(theta)])


def _cone_capture(*, hidden: set[int], bad_depth: dict[int, float] | None = None) -> Capture:
    """A still camera looking at LEDs on a cone, with each LED's depth in the depth map.

    `bad_depth` adds meters to an LED's depth, the way a reading off a branch behind the LED
    would be wrong.
    """
    bad_depth = bad_depth or {}
    n = CONE_LED_COUNT
    world = np.array([_on_cone(i) for i in range(n)])
    camera = world @ np.diag([1.0, -1.0, -1.0])  # UPRIGHT.T @ p, since UPRIGHT is diagonal.
    depths = camera[:, 2] + np.array([bad_depth.get(i, 0.0) for i in range(n)])
    pixels = np.round(
        np.column_stack(
            [
                CONE_CX + CONE_FX * camera[:, 0] / camera[:, 2],
                CONE_CY + CONE_FX * camera[:, 1] / camera[:, 2],
            ]
        )
    ).astype(int)
    n_frames = int(4 * SLOT_COUNT * SLOT_SECONDS * FPS)
    times = 100.0 + np.arange(n_frames) / FPS
    frames = []
    for t in times:
        slot = int((t - 100.0) / SLOT_SECONDS) % SLOT_COUNT
        frame = np.zeros((CONE_HEIGHT_PX, CONE_WIDTH), np.uint8)
        for i, (u, v) in enumerate(pixels):
            lit = slot == ALL_ON or (slot >= 2 and bit(i, slot - 2))
            if lit and i not in hidden:
                frame[v - 1 : v + 2, u - 1 : u + 2] = 255
        frames.append(frame)
    # Each LED's 3x3 patch holds its depth, so _unproject reads it back. Full resolution, since
    # the LEDs are 15 px apart here and quarter-resolution patches would overlap.
    depth = np.full((CONE_HEIGHT_PX, CONE_WIDTH), 0.0)
    for (u, v), d in zip(pixels, depths, strict=True):
        depth[v - 1 : v + 2, u - 1 : u + 2] = d
    return Capture(
        times=times,
        rotations=np.repeat(UPRIGHT[None], n_frames, axis=0),
        positions=np.zeros((n_frames, 3)),
        intrinsics=np.tile([CONE_FX, CONE_FX, CONE_CX, CONE_CY], (n_frames, 1)),
        frames=frames,
        depth=lambda _: depth,
    )


def test_solve_snaps_interpolated_leds_onto_a_fitted_cone():
    # Ring 2 (LEDs 10 to 14) is hidden. The strand is boustrophedon, so LED 9 ends ring 1 on
    # the right and LED 15 starts ring 3 on the left: the chord between them crosses the whole
    # front of the cone, and linear interpolation puts the ring on a diagonal through its
    # interior. The cone fit puts every LED back on the surface.
    capture = _cone_capture(hidden=set(range(10, 15)))

    solution = solve(capture, led_count=CONE_LED_COUNT, strand_length=50)

    assert solution.cone is not None
    assert solution.suspects == []
    assert solution.cone.axis_x == pytest.approx(0.0, abs=0.05)
    assert solution.cone.axis_z == pytest.approx(-CONE_DISTANCE, abs=0.05)
    assert solution.cone.slope == pytest.approx(CONE_BASE_RADIUS / CONE_HEIGHT, abs=0.05)
    assert solution.cone.apex_y == pytest.approx(CONE_BOTTOM + CONE_HEIGHT, abs=0.3)
    cone = solution.cone
    for led in solution.leds[10:15]:
        radius = math.hypot(led.x - cone.axis_x, led.z - cone.axis_z)
        assert radius == pytest.approx(cone.radius(led.y), abs=1e-9)
    # Snap keeps the chord's angle around the axis and height, and the chord sweeps from ring
    # 1's right end to ring 3's left end, so the ring ramps in height as it crosses the front.
    # Linear interpolation alone would have put it on a straight line through the axis.
    assert solution.leds[10].y < solution.leds[12].y < solution.leds[14].y
    assert all(0.25 < math.hypot(led.x, led.z + CONE_DISTANCE) for led in solution.leds[10:15])


def test_solve_falls_back_to_linear_when_there_is_no_cone():
    capture, truth = _synthetic(8, hidden={3})

    solution = solve(capture, led_count=8, strand_length=50)

    assert solution.cone is None
    assert solution.suspects == []
    np.testing.assert_allclose(
        (solution.leds[3].x, solution.leds[3].y, solution.leds[3].z), truth[3], atol=0.01
    )


def test_solve_interpolates_a_suspect_onto_the_cone_and_flags_it():
    # LED 7's depth reads 1 m too deep, the branch behind it. It lands 0.9 m from each of its
    # neighbors, LEDs 6 and 8, and is dropped; the tree capture's bad placements were 0.5 to
    # 4.8 m from theirs.
    capture = _cone_capture(hidden=set(), bad_depth={7: 1.0})

    solution = solve(capture, led_count=CONE_LED_COUNT, strand_length=50)

    assert solution.suspects == [7]
    led = solution.leds[7]
    assert led.views == 0 and led.suspect
    expected = start_view(capture.rotations[0]) @ _on_cone(7)
    np.testing.assert_allclose((led.x, led.y, led.z), expected, atol=0.05)
    assert [other.index for other in solution.leds if other.suspect] == [7]


def test_solve_leaves_a_strands_head_off_the_cone_and_flags_it():
    # Ring 0 (LEDs 0 to 4) is the strand's head: nothing placed below it, so the only guess is
    # the line through ring 1 extended, which on a wrapping strand points away from the tree.
    # It stays at that guess rather than snapping to the cone, and says so.
    capture = _cone_capture(hidden=set(range(5)))

    solution = solve(capture, led_count=CONE_LED_COUNT, strand_length=50)

    assert solution.cone is not None
    assert [led.index for led in solution.leds if led.extrapolated] == [0, 1, 2, 3, 4]
    assert all(led.views == 0 and not led.suspect for led in solution.leds[:5])
    cone = solution.cone
    off_cone = [
        abs(math.hypot(led.x - cone.axis_x, led.z - cone.axis_z) - cone.radius(led.y))
        for led in solution.leds[:5]
    ]
    assert min(off_cone) > 0.01


def test_solve_snaps_a_hidden_run_mid_strand_without_flagging_it():
    capture = _cone_capture(hidden=set(range(10, 15)))

    solution = solve(capture, led_count=CONE_LED_COUNT, strand_length=50)

    assert [led.index for led in solution.leds if led.extrapolated] == []
    cone = solution.cone
    assert cone is not None
    for led in solution.leds[10:15]:
        assert math.hypot(led.x - cone.axis_x, led.z - cone.axis_z) == pytest.approx(
            cone.radius(led.y), abs=1e-9
        )


def test_read_reject_reads_indices_and_skips_comments(tmp_path):
    path = tmp_path / "reject.txt"
    path.write_text("80\n# a comment\n  189 # trailing comment\n\n280\n80\n")

    assert read_reject(path, led_count=400) == {80, 189, 280}


@pytest.mark.parametrize(
    ("text", "match"),
    [
        ("80\nx\n", "line 2: expected an LED index"),
        ("80\n400\n", "line 2: LED 400 is outside 0 to 399"),
        ("80\n-1\n", "line 2: LED -1 is outside 0 to 399"),
    ],
)
def test_read_reject_rejects_malformed_files(tmp_path, text, match):
    path = tmp_path / "reject.txt"
    path.write_text(text)

    with pytest.raises(ValueError, match=match):
        read_reject(path, led_count=400)


def test_read_reject_takes_an_empty_list(tmp_path):
    path = tmp_path / "reject.txt"
    path.write_text("# nothing yet\n")

    assert read_reject(path, led_count=400) == set()


def test_solve_rejects_a_placement_the_both_sides_rule_spares():
    # LED 80 in the tree capture: 0.77 m from LED 82 but only 0.34 m from LED 78, so no
    # automatic rule catches it. With it rejected, it's interpolated from 78 and 82 onto the
    # cone, and it isn't a suspect since its placement never happened.
    capture = _cone_capture(hidden=set(), bad_depth={8: 0.3})

    without = solve(capture, led_count=CONE_LED_COUNT, strand_length=50)
    assert 8 not in without.suspects

    solution = solve(capture, led_count=CONE_LED_COUNT, strand_length=50, reject={8})

    led = solution.leds[8]
    assert led.views == 0 and not led.suspect and not led.extrapolated
    expected = start_view(capture.rotations[0]) @ _on_cone(8)
    np.testing.assert_allclose((led.x, led.y, led.z), expected, atol=0.05)
    assert solution.cone is not None
    # The rejected placement is out of the fit too: the cone is the same as with LED 8 hidden.
    hidden = solve(
        _cone_capture(hidden={8}, bad_depth={}), led_count=CONE_LED_COUNT, strand_length=50
    )
    assert solution.cone is not None and hidden.cone is not None
    assert solution.cone.axis_z == pytest.approx(hidden.cone.axis_z, abs=1e-9)


def test_solve_rejecting_too_many_leds_raises():
    capture, _ = _synthetic(8, hidden=set())

    with pytest.raises(ValueError, match="rejecting 0, 1, 2, 3, 4, 5, 6 leaves 1 placed LEDs"):
        solve(capture, led_count=8, strand_length=50, reject=set(range(7)))

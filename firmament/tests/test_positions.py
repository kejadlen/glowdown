import pytest

from firmament.cone import Cone
from firmament.positions import Led, read_leds, write_leds


def _write(tmp_path, text):
    path = tmp_path / "leds.csv"
    path.write_text(text)
    return path


def test_reads_each_led_in_order(tmp_path):
    path = _write(
        tmp_path, "index,x,y,z,views,suspect,extrapolated\n0,0.1,0.2,0.3,2,0,1\n1,-1,0,1.5,0,1,0\n"
    )
    assert read_leds(path) == (
        [
            Led(0, 0.1, 0.2, 0.3, 2, False, True),
            Led(1, -1.0, 0.0, 1.5, 0, True, False),
        ],
        None,
    )


def test_finds_columns_by_name_and_ignores_extras(tmp_path):
    path = _write(
        tmp_path, "views,extrapolated,suspect,z,y,x,index\n1,0,1,3,2,1,0\n0,1,0,6,5,4,1\n"
    )
    assert read_leds(path) == (
        [
            Led(0, 1.0, 2.0, 3.0, 1, True, False),
            Led(1, 4.0, 5.0, 6.0, 0, False, True),
        ],
        None,
    )


def test_reads_a_file_from_before_the_flag_columns(tmp_path):
    path = _write(tmp_path, "index,x,y,z,views\n0,0.1,0.2,0.3,2\n1,-1,0,1.5,0\n")

    assert read_leds(path) == (
        [
            Led(0, 0.1, 0.2, 0.3, 2, False, False),
            Led(1, -1.0, 0.0, 1.5, 0, False, False),
        ],
        None,
    )


def test_reads_a_file_from_before_the_extrapolated_column(tmp_path):
    path = _write(tmp_path, "index,x,y,z,views,suspect\n0,0.1,0.2,0.3,2,1\n1,-1,0,1.5,0,0\n")

    assert read_leds(path) == (
        [
            Led(0, 0.1, 0.2, 0.3, 2, True, False),
            Led(1, -1.0, 0.0, 1.5, 0, False, False),
        ],
        None,
    )


@pytest.mark.parametrize(
    ("text", "match"),
    [
        ("index,x,y,views\n0,1,2,0\n1,1,2,0\n", "missing column z"),
        ("index,x,y,z,views\n0,0,0,0,0\n2,0,0,0,0\n", "expected LED 1 next, found 2"),
        ("index,x,y,z,views\n0,0,0,0,0\n0,0,0,0,0\n", "expected LED 1 next, found 0"),
        ("index,x,y,z,views\n0,0,0,0,0\n1,a,0,0,0\n", "line 3: expected whole numbers"),
        ("index,x,y,z,views\n0,0,0,0,0\n1,0,0,0\n", "line 3: expected whole numbers"),
        ("index,x,y,z,views\n0,0,0,0,0\n1,0,nan,0,0\n", "line 3: x, y, and z must be finite"),
        ("index,x,y,z,views\n0,0,0,0,-1\n1,0,0,0,0\n", "line 2: views must be 0 or more"),
        ("index,x,y,z,views,suspect\n0,0,0,0,0,1\n1,0,0,0,0,2\n", "line 3: suspect must be 0 or 1"),
        (
            "index,x,y,z,views,extrapolated\n0,0,0,0,0,1\n1,0,0,0,0,x\n",
            "line 3: extrapolated must be 0 or 1",
        ),
        ("index,x,y,z,views\n0,0,0,0,0\n", "1 LEDs is outside 2 to 500"),
        ("", "missing column index"),
    ],
)
def test_rejects_malformed_files(tmp_path, text, match):
    with pytest.raises(ValueError, match=match):
        read_leds(_write(tmp_path, text))


def test_reads_the_cone_from_the_file(tmp_path):
    path = _write(
        tmp_path,
        "index,x,y,z,views,suspect,extrapolated,cone_axis_x,cone_axis_z,cone_apex_y,cone_slope\n"
        "0,0.1,0.2,0.3,2,0,0,-0.0371,-2.1470,1.1110,0.2003\n"
        "1,-1,0,1.5,0,0,0,-0.0371,-2.1470,1.1110,0.2003\n",
    )

    leds, cone = read_leds(path)

    assert cone == Cone(axis_x=-0.0371, axis_z=-2.1470, apex_y=1.1110, slope=0.2003)
    assert [led.index for led in leds] == [0, 1]


def test_write_leds_round_trips_the_cone(tmp_path):
    cone = Cone(axis_x=-0.03714, axis_z=-2.14701, apex_y=1.11106, slope=0.20034)
    path = tmp_path / "leds.csv"

    write_leds(
        path, [Led(0, 0.0, 0.0, 0.0, 1, False, False), Led(1, 0.1, 0.0, 0.0, 0, False, False)], cone
    )

    assert read_leds(path) == (
        [Led(0, 0.0, 0.0, 0.0, 1, False, False), Led(1, 0.1, 0.0, 0.0, 0, False, False)],
        Cone(axis_x=-0.0371, axis_z=-2.147, apex_y=1.1111, slope=0.2003),  # 4 decimal places.
    )


def test_write_leds_leaves_the_cone_columns_out_when_there_is_no_cone(tmp_path):
    path = tmp_path / "leds.csv"

    write_leds(
        path, [Led(0, 0.0, 0.0, 0.0, 1, False, False), Led(1, 0.1, 0.0, 0.0, 0, False, False)]
    )

    assert read_leds(path) == (
        [Led(0, 0.0, 0.0, 0.0, 1, False, False), Led(1, 0.1, 0.0, 0.0, 0, False, False)],
        None,
    )
    assert "cone_" not in path.read_text().splitlines()[0]


@pytest.mark.parametrize(
    "value",
    ["-0.04,-2.15,1.11,0\n", "-0.04,-2.15,1.11,x\n", "-0.04,-2.15,1.11,nan\n"],
)
def test_rejects_a_cone_with_a_bad_slope_or_numbers(tmp_path, value):
    path = _write(
        tmp_path,
        f"index,x,y,z,views,cone_axis_x,cone_axis_z,cone_apex_y,cone_slope\n0,0,0,0,1,{value}",
    )

    with pytest.raises(ValueError, match="line 2"):
        read_leds(path)


def test_rejects_a_file_with_only_some_cone_columns(tmp_path):
    path = _write(tmp_path, "index,x,y,z,views,cone_axis_x,cone_axis_z\n0,0,0,0,1,0,0\n")

    with pytest.raises(ValueError, match="missing column cone_apex_y, cone_slope"):
        read_leds(path)

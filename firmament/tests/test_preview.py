from firmament.positions import Led
from firmament.preview import group, groups, label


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

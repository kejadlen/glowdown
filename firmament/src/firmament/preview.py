"""A live 3D preview of the LEDs in the Rerun viewer."""

from collections.abc import Sequence

import rerun as rr

from firmament.positions import Led

# Unlit LEDs as faint dots, so the strand's shape stays visible when the effect is dark.
# Every LED the solver didn't see is a guess, and each kind of guess gets its own color; the
# warm ones are the guesses to distrust most.
SOCKET_COLORS = {
    "seen": (60, 60, 60),
    "interpolated": (150, 50, 150),
    "extrapolated": (230, 140, 40),
    "suspect": (220, 50, 50),
}
SOCKET_RADIUS = 0.006
LED_RADIUS = 0.015
LED_SHADING = {
    name: rr.components.PointShading.Gradient if name == "seen" else rr.components.PointShading.Flat
    for name in SOCKET_COLORS
}
GROUP_ORDER = ("seen", "suspect", "extrapolated", "interpolated")


def group(led: Led) -> str:
    """The one group an LED belongs to: what kind of guess its position is, if it is one."""
    if led.views > 0:
        return "seen"
    if led.suspect:
        return "suspect"
    if led.extrapolated:
        return "extrapolated"
    return "interpolated"


def groups(leds: Sequence[Led]) -> dict[str, list[int]]:
    """Indices into `leds` for each group an LED belongs to, in GROUP_ORDER."""
    by_group: dict[str, list[int]] = {name: [] for name in GROUP_ORDER}
    for i, led in enumerate(leds):
        by_group[group(led)].append(i)
    return by_group


def label(led: Led) -> str:
    if led.views > 0:
        return f"LED {led.index}, {led.views} view{'' if led.views == 1 else 's'}"
    kind = {"suspect": "suspect", "extrapolated": "extrapolated"}.get(group(led), "interpolated")
    return f"LED {led.index}, {kind}"


class Preview:
    def __init__(self, leds: Sequence[Led], *, spawn: bool = True) -> None:
        rr.init("firmament", spawn=spawn)
        rr.log("/", rr.ViewCoordinates.RIGHT_HAND_Y_UP, static=True)
        self._positions = [(led.x, led.y, led.z) for led in leds]
        self._labels = [label(led) for led in leds]
        self._groups = {name: indices for name, indices in groups(leds).items() if indices}
        for name, indices in self._groups.items():
            rr.log(
                f"sockets/{name}",
                rr.Points3D(
                    [self._positions[i] for i in indices],
                    colors=SOCKET_COLORS[name],
                    radii=SOCKET_RADIUS,
                    labels=[self._labels[i] for i in indices],
                    show_labels=False,
                ),
                static=True,
            )

    def show(self, t: float, frame: bytes) -> None:
        """Show one unscaled RGB frame at `t` seconds; black LEDs are left out."""
        rr.set_time("t", duration=t)
        for name, indices in self._groups.items():
            lit = [i for i in indices if any(frame[3 * i : 3 * i + 3])]
            rr.log(
                f"leds/{name}",
                rr.Points3D(
                    [self._positions[i] for i in lit],
                    colors=[tuple(frame[3 * i : 3 * i + 3]) for i in lit],
                    radii=LED_RADIUS,
                    labels=[self._labels[i] for i in lit],
                    show_labels=False,
                    point_shading=LED_SHADING[name],
                ),
            )

"""Fit an upright cone to points that lie on its surface, and snap points onto it.

The fit is closed-form, in two stages: the axis is a least-squares circle through the points in
each of several height bands, averaged; with the axis fixed, each point gives a (height, radius)
sample, and a line through them gives the apex and the slope. An upright cone is the prior for a
tree, where the LEDs wrap a roughly conical surface.
"""

import itertools
import math
from dataclasses import dataclass

import numpy as np

# Points per height band; the band edges are quantiles of height, so each band holds its share.
BANDS = 4
# A circle needs three points that don't sit on a line, and a few more to be worth averaging.
MIN_POINTS = 4 * BANDS
# The axis each band finds shouldn't scatter from its mean by more than this share of the
# base radius. A narrow arc of a cone lets its circle slide along the arc's bisector, and a
# tilted cone moves its axis steadily with height; both show up here before anything else.
MAX_AXIS_SPREAD = 0.15
# With the axis fixed, 90% of the points should lie within this share of the mean radius of
# the (height, radius) line. LEDs on branches sit a few centimeters off a clean cone, which is
# about a quarter of a tree's radius; a sphere or a blob of scatter is far off it.
MAX_RADIAL_RESIDUAL = 0.35
# A cone's radius shrinks with height, and the line through (height, radius) must show that; a
# slope any closer to 0 is a cylinder, whose apex is at infinity.
MIN_SLOPE = 0.05


class NotACone(ValueError):
    """The points don't lie on a cone the fit can trust."""


@dataclass(frozen=True)
class Cone:
    """An upright cone, apex up: a vertical axis through (axis_x, axis_z) and a line in
    (height, radius) that reaches radius 0 at `apex_y`."""

    axis_x: float
    axis_z: float
    apex_y: float
    slope: float  # Radius shrinks by this many meters per meter of height.

    def radius(self, y: float | np.ndarray) -> float | np.ndarray:
        return self.slope * (self.apex_y - y)

    def theta(self, points: np.ndarray) -> np.ndarray:
        """Angle of each point around the axis, 0 at +z and increasing toward +x (clockwise
        seen from above the apex, in the start view where x is right and z is back)."""
        d = np.asarray(points) - [self.axis_x, 0.0, self.axis_z]
        return np.arctan2(d[..., 0], d[..., 2])

    def snap(self, points: np.ndarray) -> np.ndarray:
        """Move each point to the cone's surface, keeping its height and angle around the
        axis."""
        points = np.asarray(points, dtype=float)
        snapped = points.copy()
        r = self.radius(points[..., 1])
        theta = self.theta(points)
        snapped[..., 0] = self.axis_x + r * np.sin(theta)
        snapped[..., 2] = self.axis_z + r * np.cos(theta)
        return snapped

    @classmethod
    def fit(cls, points: np.ndarray) -> "Cone":
        """Fit a cone to points on its surface, raising NotACone if they don't form one."""
        points = np.asarray(points, dtype=float)
        if points.ndim != 2 or points.shape[1:] != (3,):
            raise ValueError(f"expected an (n, 3) array of points, got shape {points.shape}")
        if len(points) < MIN_POINTS:
            raise NotACone(f"{len(points)} points; a cone needs at least {MIN_POINTS}")
        x, y, z = points.T
        edges = np.quantile(y, np.linspace(0, 1, BANDS + 1))
        circles = []
        for lo, hi in itertools.pairwise(edges):
            in_band = (y >= lo) & (y <= hi)
            circles.append(_circle(x[in_band], z[in_band]))
        axes = np.array([(cx, cz) for cx, cz, _ in circles])
        axis_x, axis_z = axes.mean(axis=0)
        spread = math.sqrt(float(np.mean(np.sum((axes - [axis_x, axis_z]) ** 2, axis=1))))
        base_radius = max(r for _, _, r in circles)
        if spread > MAX_AXIS_SPREAD * base_radius:
            raise NotACone(
                f"the axis moves {spread:.2f} m from band to band, over the "
                f"{MAX_AXIS_SPREAD * base_radius:.2f} m allowed for a cone of base radius "
                f"{base_radius:.2f} m; the points may cover too narrow an arc"
            )
        radius = np.hypot(x - axis_x, z - axis_z)
        slope, intercept = _line(y, radius)
        if slope > -MIN_SLOPE:
            raise NotACone(
                f"radius barely changes with height (slope {slope:+.3f}); "
                "that's a cylinder, not a cone"
            )
        residual = float(np.percentile(np.abs(radius - (slope * y + intercept)), 90))
        if residual > MAX_RADIAL_RESIDUAL * radius.mean():
            raise NotACone(
                f"points lie up to {residual:.2f} m from the cone's surface, over the "
                f"{MAX_RADIAL_RESIDUAL * radius.mean():.2f} m allowed for a cone of mean radius "
                f"{radius.mean():.2f} m"
            )
        return cls(float(axis_x), float(axis_z), float(-intercept / slope), float(-slope))

    def __str__(self) -> str:
        base = self.radius(self.apex_y - 1.0)
        return (
            f"cone with axis through ({self.axis_x:.2f}, {self.axis_z:.2f}), apex at y={self.apex_y:.2f}, "
            f"radius {base:.2f} m one meter below the apex"
        )


def _circle(x: np.ndarray, z: np.ndarray) -> tuple[float, float, float]:
    """Least-squares circle through (x, z) points, as center (x, z) and radius."""
    A = np.column_stack([2 * x, 2 * z, np.ones_like(x)])
    b = x * x + z * z
    (cx, cz, c), _, rank, _ = np.linalg.lstsq(A, b, rcond=None)
    if rank < 3:
        raise NotACone("points in a height band lie on a line, so they don't encircle the axis")
    r2 = c + cx * cx + cz * cz
    if r2 <= 0:
        raise NotACone("points in a height band lie on a line, so they don't encircle the axis")
    return float(cx), float(cz), float(math.sqrt(r2))


def _line(y: np.ndarray, r: np.ndarray) -> tuple[float, float]:
    """Least-squares line r = slope * y + intercept."""
    (slope, intercept), *_ = np.linalg.lstsq(np.column_stack([y, np.ones_like(y)]), r, rcond=None)
    return float(slope), float(intercept)

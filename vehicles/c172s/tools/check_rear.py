# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Verify the composed rear glazing and its cabin handoff in aircraft metres."""

import argparse
import json
from pathlib import Path

import numpy as np
from pxr import Usd

from check_fairness import triangles
from skin_body import panes


def perimeter(actual, expected, label):
    """Match every cut vertex in winding order, independent of the first vertex."""
    if actual.shape != expected.shape:
        raise ValueError(f"{label} has a different number of boundary stations")
    start = np.argmin(np.linalg.norm(actual - expected[0], axis=1))
    error = np.linalg.norm(np.roll(actual, -start, axis=0) - expected, axis=1)
    if not np.all(error < 1e-6):
        raise ValueError(f"{label} and the cabin survey disagree")
    print(f"{label} has {len(actual)} stations, maximum error {error.max()*1000:.6f} mm")


def verify_screws(stage):
    """Require five separate heads, each crossing the outer face of the header."""
    sheet = triangles(stage, "CabinTrim WindowSurrounds/WhitePaint")
    heads = triangles(stage, "WindowSurrounds/UpperRetainerScrews")
    points = np.unique(heads.reshape(-1, 3), axis=0)
    groups = np.split(points, np.flatnonzero(np.diff(points[:, 0]) > .05) + 1)
    if len(groups) != 5:
        raise ValueError("expected five distinct upper retainer screws")
    exposure = []
    for head in groups:
        lo, hi = head[:, :2].min(0), head[:, :2].max(0)
        overlap = (sheet[:, :, :2].max(1) >= lo) & (sheet[:, :, :2].min(1) <= hi)
        local = sheet[overlap.all(1)]
        edges = local[:, 1:] - local[:, :1]
        good = abs(np.linalg.det(edges[:, :, :2])) > 1e-10
        edges, local = edges[good], local[good]
        delta = head[:, None, :2] - local[None, :, 0, :2]
        uv = np.einsum("aji,jik->ajk", delta, np.linalg.inv(edges[:, :, :2]))
        inside = (uv.sum(2) <= 1) & (uv.min(2) >= 0)
        z = local[None, :, 0, 2] + (uv * edges[None, :, :, 2]).sum(2)
        height = head[:, 2] - np.where(inside, z, -np.inf).max(1)
        if not np.isfinite(height).all() or height.min() >= 0 or height.max() <= 0:
            raise ValueError("floating or buried retainer screw")
        exposure.append(round(float(height.max()) * 1000, 3))
    print("Upper screw exposure in vertical mm", exposure)


def verify(stage, survey):
    """Check the port and starboard runs and the uninterrupted centre section."""
    verify_screws(stage)
    rings = panes(stage)
    if set(rings) != {"screen", "back", (-1, "rear"), (1, "rear")}:
        raise ValueError("expected four fixed glazing boundaries including a single rear disc")
    for name in ("rear", "back"):
        left = np.asarray(survey[name + "Left"])
        right = np.asarray(survey[name + "Right"])
        delta = left * [-1, 1, 1] - right[::-1]
        if not np.all(np.linalg.norm(delta, axis=1) <= .001):
            raise ValueError(f"{name} rim differs by more than 1 mm across the centreline")
        if name == "rear":
            perimeter(rings[-1, name], left, "port quarter")
            perimeter(rings[1, name], right, "starboard quarter")
        else:
            if not np.array_equal(left[[0,-1]], right[[-1,0]]):
                raise ValueError("rear runs must meet at the header and sill")
            perimeter(rings[name], np.vstack((left[:-1], right[:-1])), "rear")

    glass = triangles(stage, "CabinGlass")
    rear = glass[glass[:, :, 1].max(1) < -.5]
    points, ids = np.unique(rear.reshape(-1, 3), axis=0, return_inverse=True)
    faces = ids.reshape(-1, 3)
    edges = np.stack((faces, np.roll(faces, 1, axis=1)), axis=-1).reshape(-1, 2)
    edges, count = np.unique(np.sort(edges, axis=1), axis=0, return_counts=True)
    if count.max() > 2 or len(points) - len(edges) + len(faces) != 3:
        raise ValueError("rear glazing must form three separate discs")
    centre = np.all(abs(points[edges,0]) < 1e-6, axis=1)
    if not centre.any() or np.any(count[centre] != 2):
        raise ValueError("open or missing joint between the two hands of the rear glass")
    rubber = triangles(stage, "WindowSurrounds/QuarterSeal")
    if np.any((abs(rubber[:,:,0]) < .002) & (rubber[:,:,1] < -1.35) & (rubber[:,:,1] > -1.60)):
        raise ValueError("seal crosses the clear field of the rear window")
    print("Three rear discs, mirrored rims and a clear centreline")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("aircraft", type=Path)
    parser.add_argument("survey", type=Path, help="inside grid or rear opening export")
    args = parser.parse_args()
    data = json.loads(args.survey.read_text())
    if "-1.80" in data:
        data = data["-1.80"][0]["openings"]
    verify(Usd.Stage.Open(str(args.aircraft.resolve())), data)

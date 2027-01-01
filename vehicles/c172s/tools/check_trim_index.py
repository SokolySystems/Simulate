# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Project the installed trim wheel, painted wire and arrow onto fixed camera rays."""

import argparse
import json
from pathlib import Path

import numpy as np
from pxr import Usd, UsdGeom

from cabin_stations import to_survey

DESIGN = Path(__file__).resolve().parent.parent / "design/survey"
CABIN = "/C172/Cabin/"
TRIM = CABIN+"Controls/Trim/"


def project(view, points):
    """Oriented pixels, top-left origin. Axes are rows in the installed metre frame."""
    xyz = (points - view["eye"]) @ np.asarray(view["axes"]).T
    if np.any(xyz[..., 2] <= 0.):
        raise ValueError("landmark behind camera")
    q = xyz[..., :2] / xyz[..., 2:]
    distortion = 1. + view.get("k1", 0.) * (q*q).sum(-1, keepdims=True)
    return [view["cx"], view["cy"]] + view["f"] * q * distortion


def read(stage, path):
    mesh = UsdGeom.Mesh.Get(stage, path)
    points = np.asarray(mesh.GetPointsAttr().Get(), float)
    if not np.isfinite(points).all():
        raise ValueError("nonfinite installed coordinates at "+path)
    m = np.asarray(UsdGeom.XformCache().GetLocalToWorldTransform(mesh.GetPrim()))
    return mesh, points @ m[:3,:3] + m[3,:3]


def components(mesh, points):
    """Connected components after joining any duplicate vertices on hard edges."""
    unique, inverse = np.unique(points, axis=0, return_inverse=True)
    labels = np.arange(len(unique))
    tri = inverse.ravel()[np.asarray(mesh.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)]
    while True:
        previous = labels.copy()
        np.minimum.at(labels, tri, labels[tri].min(axis=1, keepdims=True))
        labels = labels[labels]
        if np.array_equal(previous, labels):
            break
    for label in np.unique(labels):
        yield unique[labels == label]


def hardware(stage):
    """Read centres from opposing moulded surfaces, independent of export order."""
    mesh, points = read(stage, TRIM+"HardRubber")
    centres = np.array([(p.min(0)+p.max(0))/2 for p in components(mesh, points)])
    prim = mesh.GetPrim()
    m = np.asarray(UsdGeom.XformCache().GetLocalToWorldTransform(prim))
    pivot = np.array(prim.GetAttribute("sim:control0:origin").Get())
    axis = np.array(prim.GetAttribute("sim:control0:axis").Get())
    pivot = pivot @ m[:3,:3] + m[3,:3]
    axis = axis @ m[:3,:3]
    if np.linalg.norm(axis - [-1., 0., 0.]) > 1.e-7:
        raise ValueError("trim wheel axis")
    radius = np.linalg.norm(centres - pivot, axis=1)
    if np.ptp(radius) > .00001 or np.linalg.norm(centres.mean(0)-pivot) > .00001:
        raise ValueError("asymmetric trim mouldings")
    arrow = read(stage, CABIN+"InstrumentPanel/Surround/TrimReference")[1]
    tip = arrow[arrow[:, 0] == arrow[:, 0].max()].mean(0)
    selector, wire = read(stage, CABIN+"Controls/TrimPointer/Selector")
    slide = np.array(selector.GetPrim().GetAttribute("sim:control0:axis").Get())
    gain = selector.GetPrim().GetAttribute("sim:control0:perUnit").Get()
    m = np.asarray(UsdGeom.XformCache().GetLocalToWorldTransform(selector.GetPrim()))
    slide = slide @ m[:3,:3]
    return pivot, centres, tip, (wire.min(0)+wire.max(0))/2, slide * gain


def ordered(pivot, centres, turns):
    """Count from aircraft forward toward the crown, then toward the pilot."""
    angle = -turns * 2*np.pi
    c, s = np.cos(angle), np.sin(angle)
    rows = pivot + (centres-pivot) @ np.array([[1,0,0], [0,c,s], [0,-s,c]])
    _, y, z = (to_survey(rows)-to_survey(pivot)).T
    angles = np.arctan2(z, y) % (2*np.pi)
    index = np.argsort(angles)
    spacing = np.diff(np.r_[angles[index], angles[index[0]]+2*np.pi])
    if np.max(abs(spacing-2*np.pi/len(rows))) > 1.e-4:
        raise ValueError("irregular mould spacing")
    return rows[index]


def compare(parts, cameras, zero=False):
    """One angle per session. No per-image geometry deformation or camera update."""
    pivot, beads, tip, wire, slide = parts
    if len(beads) not in (24, 26):
        raise ValueError(f"unexpected trim wheel ({len(beads)} stops)")
    points = json.loads((DESIGN/"trim_points.json").read_text())
    result = {}
    for shot, frame in points.items():
        camera = cameras[shot]
        command = 0. if zero else camera["pitch_trim"]
        # Same nominal simple-plant gearing as the 172S survey harness.
        turns = command * (22. if command > 0. else 19.) * 3. / 41.
        placed = ordered(pivot, beads, turns)
        first = frame["first"] + (len(beads)-24)//2
        ids = (first + np.arange(len(frame["beads"]))) % len(beads)
        delta = project(camera, placed[ids]) - frame["beads"]
        row = dict(role=frame["role"], visible=frame["visible"], beads=delta.tolist())
        for name, p in (("arrow", tip), ("wire", wire+command*slide)):
            if frame[name] is not None:
                row[name] = (project(camera, p) - frame[name]).tolist()
        result[shot] = row
    return result


def scores(result, split):
    """Euclidean pixel error with and without the three far tangent picks."""
    selected = [r for r in result.values() if r["role"] == split]
    for key in ("raw", "visible", "arrow", "wire"):
        def samples(r):
            if key == "raw":
                return r["beads"]
            if key == "visible":
                return r["beads"][:r["visible"]]
            return [r[key]] if key in r else []
        errors = np.linalg.norm(np.vstack([p for r in selected for p in samples(r)]),axis=1)
        # All ten HEIF frames are 4032 x 3024 or the rotated equivalent.
        med, p95, worst = np.percentile(errors * (4032/1440), [50,95,100])
        print(f"{split} {key} n={len(errors)} mean={errors.mean():.2f} max={errors.max():.2f} "
              f"at 1440 px, original median {med:.2f}, p95 {p95:.2f}, max {worst:.2f} px")
        yield key, errors


def verify(stage, baseline=False, zero=False, verbose=False):
    cameras = json.loads((DESIGN/"trim.json").read_text())
    parts = hardware(stage)
    result = compare(parts, cameras, zero)
    if not baseline and len(parts[1]) != 24:
        raise ValueError("expected 24 mouldings on 0713656-1")
    for split in ("fit","held"):
        d = dict(scores(result, split))
        if not baseline and not zero:
            for item, limit, worst in (("visible",6.3,18.6), ("raw",6.3,18.6),
                                        ("arrow",9.,19.), ("wire",6.3,12.)):
                if d[item].mean() > limit or d[item].max() > worst:
                    raise ValueError(f"trim {item} drifted on {split} cameras")
    if verbose:
        print(json.dumps(result,indent=2))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("usd",type=Path)
    parser.add_argument("--zero",action="store_true",help="neutral wheel and pointer")
    parser.add_argument("--baseline",action="store_true",help="include previous 26-stop design")
    parser.add_argument("--verbose",action="store_true",help="also give signed pixel residuals")
    args = parser.parse_args()
    verify(Usd.Stage.Open(str(args.usd)),args.baseline,args.zero,args.verbose)

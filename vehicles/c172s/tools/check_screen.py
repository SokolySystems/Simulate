"""Check the cut pane, extrusion and optional independent photo measurements.

Supply the generated skin USD and its inside survey. The optional measurement
JSON contains rotation, perspective coefficients, crop offset, pixel scale,
visible hand and picked image points for each view. No camera is refit here.
"""
import argparse
import json
from pathlib import Path

import numpy as np
from pxr import Usd

from check_fairness import cut, triangles
from skin_foils import CAP_EDGE


def distance(samples, path):
    """Nearest finite segment for each sample, in the given units."""
    a = samples[:, None] - path[:-1]
    b = np.diff(path, axis=0)
    u = np.clip((a*b).sum(2)/np.maximum((b*b).sum(1), 1e-16), 0, 1)
    return np.linalg.norm(a-u[:, :, None]*b, axis=2).min(1)


def check_meridians(survey, pane):
    """Report tangent changes between consecutive forming rows, away from triangulation diagonals."""
    from skin_screen import wrap, POST, TURN
    half = np.asarray(survey["sill"])[32:]
    rows = wrap(half, np.asarray(survey["postRight"])[:POST+1])
    # Verify the rows against the delivered vertices before measuring curvature.
    vertices = np.unique(pane.reshape(-1,3),axis=0)
    for side in (-1,1):
        for row in rows:
            d = row[:,None]*[side,1,1]-vertices
            if np.linalg.norm(d,axis=2).min(1).max() > .0001:
                raise ValueError("forming grid differs from authored pane")
    for x in (0., .2, .25, .4, .45, .5):
        q = np.array([[np.interp(x,r[:,0],a) for a in r[:,1:].T] for r in rows])
        y,z = np.diff(q,axis=0).T
        change = np.diff(np.degrees(np.arctan2(z,-y)))
        print("both sides |x|",x,"turns deg (convex negative)",change.round(2).tolist())
        if max(change) > .05:
            raise ValueError("hollow in the front meridian")


def check_apron(stage):
    """Require the metal below each rounded glass corner to face outboard."""
    for name in ("NoseCowlingWhite", "CabinWhite"):
        faces = triangles(stage, name)
        x, y, z = faces.mean(1).T
        corner = (y > .390) & (y < .546) & (z > .227) & (z < .306)
        for side in (-1, 1):
            patch = faces[corner & (side*x > .548)]
            a, b, c = patch.transpose(1, 0, 2)
            normals = np.cross(b-a, c-a)
            if not len(patch) or (normals[:, 0]*side <= 0).any():
                raise ValueError(f"missing or folded apron at {name}, side {side}")
            cosine = normals[:, 0]*side / np.linalg.norm(normals, axis=1)
            print(name, side, "corner faces", len(patch), "min outward cosine", cosine.min())


def screen_check(stage, survey):
    """Compare the authored notch with the wing edge and print actual sections."""
    primer = triangles(stage, "HeaderBond").reshape(-1, 3)
    lip = np.asarray(survey["header"])[0, 1:]
    width = np.linalg.norm(primer[:, 1:] - lip, axis=1).max()
    print("Header bond from straight lip, mm", round(width * 1000, 3))
    if width > .012:
        raise ValueError("Opaque bond extends too far onto the pane")
    glass = triangles(stage, "CabinGlass")
    pane = glass[glass[:, :, 1].min(1) > .21]
    cap = triangles(stage, "WingServices/RootNose")
    # Test exact triangle overlap, including the cheek below the lower flank.
    from check_skin import clear
    clear(cap, pane, "windscreen and root")
    clear(triangles(stage,"HighWingTrim"), pane, "windscreen and wing")
    check_meridians(survey, pane)
    check_apron(stage)
    for hand, side in (("Left", -1), ("Right", 1)):
        rim = np.asarray(survey["bead"+hand])
        lines = cut(cap, 0, side*(CAP_EDGE+.00001)).reshape(-1,2,3)
        pts = np.linspace(rim[:-1],rim[1:],17).reshape(-1,3)
        gaps = np.min([distance(pts,line) for line in lines], axis=0)
        print(hand, "gap mm", round(1000*gaps.max(),3))
        if gaps.max() > .003:
            raise ValueError("seal exceeds bead allowance")
    for x in (0., .2, .25, .4, .45, .5, CAP_EDGE-.001001):
        section = cut(pane,0,x)
        yz = np.unique(np.round(section[:,1:]*1000,2), axis=0)
        print("x",round(x,4),"y,z mm",yz.tolist())
    return np.unique(pane.reshape(-1,3),axis=0)


def measurements(points, survey, control):
    """Print absolute normal residuals. Use the visible silhouette support hull."""
    import cv2

    rotation, b, offset, scale = control["camera"]

    def project(q):
        u = q@np.asarray(rotation).T
        depth = 1+u[:,2:]*b[3]
        return scale*((u[:,:2]*b[2]+b[:2])/depth+offset), scale*b[2]/depth.mean()

    for name, marks in control["marks"].items():
        if not marks:
            continue
        if name == "silhouette":
            uv, magnification = project(points)
            hull = cv2.convexHull(uv.astype("float32"))
            e = np.array([abs(cv2.pointPolygonTest(hull, tuple(q), True)) for q in marks])
        else:
            key = "sill" if name == "foot" else name+control["side"]
            path, magnification = project(np.asarray(survey[key]))
            e = distance(np.asarray(marks), path)
        yield name, e*1000/magnification


def photo_check(points, survey, controls):
    """Evaluate the 10/20 mm criterion for each supplied camera."""
    failures = []
    for name, control in controls.items():
        errors = dict(measurements(points, survey, control))
        med, tail = np.percentile(np.concatenate(list(errors.values())), [50,95])
        print(name, round(med,2),round(tail,2),
              {k: np.round(np.percentile(v,[50,95]),1).tolist() for k,v in errors.items()})
        if med > 10 or tail > 20:
            failures.append(name)
    if failures:
        raise ValueError("photo limits exceeded in "+", ".join(failures))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stage", type=Path)
    parser.add_argument("grid", type=Path)
    parser.add_argument("--controls", type=Path)
    args = parser.parse_args()
    openings = json.loads(args.grid.read_text())["-1.80"][0]["openings"]
    vertices = screen_check(Usd.Stage.Open(str(args.stage.resolve())), openings)
    if args.controls:
        photo_check(vertices, openings, json.loads(args.controls.read_text()))

# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Verify the composed rear glazing, hatch motion and cabin handoff in aircraft metres."""

import argparse
import json
from pathlib import Path

import numpy as np
from pxr import Gf, Usd, UsdGeom

from check_fairness import triangles
from skin_body import panes
from skin_join import cuts
from skin_mesh import inside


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


def verify_baggage(stage, survey):
    """Check the full cut, moving edge and clear opening against their own USD hosts."""
    cut, leaf, clear = [np.asarray(survey[name + "Baggage"]) for name in ("opening", "leaf", "flange")]
    for ring, host in ((cut, "CabinWhite"), (leaf, "Doors/Baggage/CabinStripe"),
                       (clear, "Jambs/BaggageBay")):
        mesh = triangles(stage, host)
        points = mesh.reshape(-1, 3)
        local = points[(points[:, 0] < -.3) & (abs(points[:, 1] + 1.41) < .26)]
        distance = np.linalg.norm(ring[:, None] - local[None, :], axis=2)
        if distance.min(1).max() > 1e-6:
            raise ValueError(f"baggage survey misses {host}")
    if not inside(leaf[:, 1:], cut[:, 1:]).all() or not inside(clear[:, 1:], leaf[:, 1:]).all():
        raise ValueError("baggage flange outside the pressing")
    gap = np.linalg.norm((cut-leaf)[:, 1:], axis=1)
    if not np.allclose(gap, .0022, atol=1e-6):
        raise ValueError("uneven baggage reveal")
    if abs(np.ptp(clear[:, 1]) - 15.25*.0254) > 1e-6:
        raise ValueError("unexpected clear width")
    print(f"Nested baggage loops, {len(leaf)} stations and {1000*np.mean(gap):.2f} mm reveal")
    verify_swing(stage)


def verify_swing(stage):
    """Retract the bolt and sample the actual composed hinge transform against the jambs."""
    mount = stage.GetPrimAtPath("/C172/Airframe/Doors/Baggage")
    spin = mount.GetAttribute("xformOp:rotateZ")
    slide = mount.GetChild("LatchTongue").GetAttribute("xformOp:translate")
    pin = np.asarray(mount.GetAttribute("xformOp:translate:pivot").Get())
    bearings = triangles(stage, "Jambs/HingePins").reshape(-1, 3)
    if abs((bearings[:, :2].min(0)+bearings[:, :2].max(0))*.5-pin[:2]).max() > 1e-6:
        raise ValueError("baggage pivot misses the pins")
    if spin.Get() != 0 or slide.Get() != Gf.Vec3d(0):
        raise ValueError("hatch must be delivered closed and latched")
    fixed = triangles(stage, "CabinWhite DoorRebates Jambs/LuggageReturn Jambs/DoorSeal "
                      "ExteriorHardware/StrikePlate Jambs/HingeWeb Jambs/Knuckles GearStruts")
    x, y, z = fixed.mean(1).T
    fixed = fixed[(x < -.28) & (abs(y+1.41) < .32) & (abs(z) < .4)]
    parts = "InnerPanel CabinStripe DoorRebates LatchTongue HingeWeb Knuckles".split()
    paint = [child.GetName() for child in mount.GetChildren() if child.GetName().startswith("Livery")]
    if any("Registration" in name for name in paint):
        raise ValueError("tail registration on the moving baggage door")
    if stage.GetPrimAtPath("/C172/Airframe/LiveryRegistrationPort") and not paint:
        raise ValueError("missing paint on the moving baggage door")
    moving = " ".join("Doors/Baggage/"+name for name in parts+paint)
    angles = (.05, .25, 1, 2, 3.7, 10, 30, 60, 72, 90)
    with Usd.EditContext(stage, stage.GetSessionLayer()):
        try:
            slide.Set(Gf.Vec3d(-.00135, .01193, 0))
            for angle in angles:
                spin.Set(-angle)
                sheet = triangles(stage, moving)
                if cuts(fixed, sheet):
                    raise ValueError(f"baggage door crosses fixed frame at {angle} degrees")
                if angle == 90 and sheet[:, :, 0].min() > -.87:
                    raise ValueError("baggage leaf failed to swing outboard")
        finally:
            spin.Clear()
            slide.Clear()
    print("Baggage door clear at sampled outward angles", angles)


def verify_entry(stage, survey, hand, sign):
    """Test the articulated exterior up to its stop, including the composed paint."""
    cut, edge, clear = [np.asarray(survey[key+hand]) for key in ("opening","leaf","flange")]
    if not (inside(edge[:,1:], cut[:,1:]).all() and inside(clear[:,1:], edge[:,1:]).all()):
        raise ValueError(f"{hand} entry flange breaks through the leaf")
    if not np.allclose(np.linalg.norm(cut[:,1:]-edge[:,1:],axis=1), .0025, atol=2e-6):
        raise ValueError(f"{hand} entry split changed")
    path = "/C172/Airframe/Doors/"+hand
    mount = stage.GetPrimAtPath(path)
    spin = mount.GetAttribute("xformOp:rotateZ")
    pin = np.asarray(mount.GetAttribute("xformOp:translate:pivot").Get())
    bearings = triangles(stage, "ExteriorHardware/HingePins").reshape(-1,3)
    bearings = bearings[sign*bearings[:,0]>0,:2]
    if abs((bearings.min(0)+bearings.max(0))*.5-pin[:2]).max()>1e-6 or spin.Get()!=0:
        raise ValueError(f"{hand} pivot misses pin or leaf delivered open")
    fixed, moving = [], []
    hosts = ("Cabin", "Jambs/", "GearStruts", "DoorRebates", "WindowSurrounds/",
             "LiftStrut", "HighWingTrim", "WingServices/", "ExteriorHardware/",
             "Rivets/Frames", "Livery", "NoseCowlingWhite", "LapJoints")
    for prim in stage.Traverse():
        if not prim.IsA(UsdGeom.Mesh):
            continue
        key = str(prim.GetPath()).removeprefix("/C172/Airframe/")
        if key.startswith("Doors/"+hand+"/") and "/Cabin/" not in key:
            moving.append(key)
        elif key.startswith(hosts):
            v = triangles(stage, key)
            low, high = v.min(1), v.max(1)
            near = (sign*v[:,:,0]).max(1) > .455
            fixed.append(v[near & (low[:,1]<.52) & (high[:,1]>-.65)
                           & (low[:,2]<.672) & (high[:,2]>-.435)])
    frame = np.vstack(fixed)
    angles = (.05,.25,.95,2,4,7,10,15,20,25,30,35,40,45,50,55,60)
    with Usd.EditContext(stage,stage.GetSessionLayer()):
        try:
            for angle in angles:
                spin.Set(sign*angle)
                leaf = triangles(stage," ".join(moving))
                if cuts(frame,leaf):
                    raise ValueError(f"{hand} entry crosses fixed exterior at {angle} degrees")
                if angle == 60 and (sign*leaf[:,:,0]).max() < 1.35:
                    raise ValueError(f"{hand} entry failed to swing outboard")
        finally:
            spin.Clear()
    print(hand, "entry clear at sampled outward angles", angles)


def verify(stage, survey):
    """Check the port and starboard runs and the uninterrupted centre section."""
    verify_screws(stage)
    if "leafBaggage" in survey:
        verify_baggage(stage, survey)
    if "leafLeft" in survey:
        verify_entry(stage, survey, "Left", -1)
        verify_entry(stage, survey, "Right", 1)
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

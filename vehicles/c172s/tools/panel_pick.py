"""Pick the installed hardware on its actual USD hinge, including a moving face legend."""

from collections import defaultdict

import numpy as np
from pxr import UsdGeom
from switchgear import CHANNEL, MASTERS, REST


def pose(prim, joint=0):
    """Resolve a joint into the same airframe frame used by the picking rays."""
    names = ("channel", "origin", "axis", "perUnit", "rest", "slides")
    channel, origin, axis, throw, rest, slides = (
        prim.GetAttribute(f"sim:control{joint}:{key}").Get() for key in names)
    t = np.array(UsdGeom.XformCache().GetLocalToWorldTransform(prim))
    point = np.asarray(origin) @ t[:3, :3] + t[3, :3]
    direction = np.asarray(axis) @ t[:3, :3]
    def xyz(p):
        return [round(float(v), 8) + 0. for v in p]
    motion = {"type": "slide" if slides else "turn", "origin": xyz(point), "axis": xyz(direction)}
    return channel, motion, throw, rest


def toggle(prim, places):
    """The photographed zero detent need not be the cold state."""
    channel, motion, throw, rest = pose(prim)
    assert rest == REST[channel]
    motion["travel"] = {label: round((i-rest)*throw, 9)+0. for i, label in enumerate(places)}
    return motion


def contacts(stages, part):
    """Only a system with this control on this panel receives a touch target."""
    names = {channel: key for key, channel in CHANNEL.items()}
    found = set()
    for stage in stages:
        groups = defaultdict(list)
        for prim in stage.Traverse():
            channel = prim.GetAttribute("sim:control0:channel").Get()
            if channel and channel.startswith("contact_") and prim.IsA(UsdGeom.Mesh):
                groups[channel].append(prim)
        for channel, group in groups.items():
            kind, name = names[channel]
            assert channel not in found
            found.add(channel)
            breaker = kind == "breaker"
            if breaker:
                key, bank, places = "cb."+name, "breakers", ("in", "out")
                pick = next(prim for prim in group if prim.GetName() == "Cap")
            else:
                key, places = "switch."+name, ("off", "on")
                bank = "power" if name in MASTERS.values() else "fuel" if name == "boost" else "lighting"
                pick, = group
            motion = toggle(pick, places)
            assert all(toggle(p, places) == motion for p in group)
            motion["drawn_at"] = places[int(REST[channel])]
            root = str(pick.GetPath())
            paths = sorted(str(p.GetPath()) for p in group if p != pick)
            ring = [s for s in paths if s.endswith("/Ring")]
            body = part(stage, root, *ring)
            touch = thumb(body, motion) if bank == "power" else body.touch()
            yield {"id": key, "panel": bank, "prims": {"moving": [root, *paths]},
                   "touch": touch, "motion": [motion]}
    assert found == set(names)


def flaps(stage, part):
    """The gate has uneven spacing. Never carry the follow-up indicator with the grip."""
    root = "/C172/Cabin/Controls/Flap/"
    paths = [root+"Selector", root+"Chrome"]
    terms = [pose(stage.GetPrimAtPath(paths[0]), i) for i in range(3)]
    assert terms == [pose(stage.GetPrimAtPath(paths[1]), i) for i in range(3)]
    names = ["flap_handle", "flap_handle_first_third", "flap_handle_last_third"]
    motion = terms[0][1]
    assert [t[0] for t in terms] == names
    assert all(t[1] == motion and t[3] == 0 for t in terms)
    marks = {}
    for i, label in enumerate(("UP", "10°", "20°", "FULL 30°")):
        weights = i, min(i, 1), max(i-2, 0)
        marks[label] = round(sum(t[2]*w/3. for t, w in zip(terms, weights, strict=True)), 10)
    motion["travel"] = marks
    return {"id": "hand.flap.handle", "panel": "flight", "increases_down": True,
            "prims": {"moving": paths},
            "touch": part(stage, paths[0]).touch(), "motion": [motion]}


def trim_wheel(stage, part):
    """Pick only the crescent that projects aft of the pedestal slot.

    Touch stays on the exposed arc. The spindle and indicator are driven
    by separate measurements. Attaching either one to the gesture would
    overwrite that feedback even when the cable or the index was stuck.
    """
    path = "/C172/Cabin/Controls/Trim/"
    rim = part(stage, path+"Yoke", path+"HardRubber")
    channel, joint, turn, rest = pose(stage.GetPrimAtPath(rim.path))
    assert channel == "trim_elevator_turns" and np.isclose(turn, 2*np.pi) and rest == 0.
    right = -np.array(joint["axis"])
    forward = rim.axes[1]
    up = np.cross(right, forward)
    center = np.array(joint["origin"])
    axial = (rim.points-center) @ right
    radius = np.linalg.norm(rim.points-center-np.outer(axial, right), axis=1)
    assert .085 < max(radius) < .086 and .0056 < max(axial) < .006
    touch = []
    # The cover and asymmetric returns reveal more at the top (0068).
    # Use overlapping short tangents to keep the adjacent pointer clear.
    for a in np.radians(np.arange(-40., 61., 10.)):
        outside = -np.cos(a)*forward + np.sin(a)*up
        tangent = np.sin(a)*forward + np.cos(a)*up
        box = {"axes": np.array([right, tangent, outside]).round(8).tolist(),
               "centre": (center + .0795*outside).round(8).tolist(),
               "half": [round(max(axial), 6), .00772, round(max(radius)-.0795, 6)]}
        touch.append(box)
    return {"id": "hand.trim.pitch", "panel": "flight", "increases_down": True, "touch": touch}


def thumb(body, motion):
    """Use the face normal for a press, never the lever arm of the rear casing."""
    box, = body.touch()
    pin = np.asarray(motion["origin"])
    depth = (np.asarray(box["centre"])-pin)@np.asarray(box["axes"][2])
    if not abs(depth) < box["half"][2]:
        raise ValueError(f"rocker pin outside case at {body.path}")
    return [dict(box, rocker=True)]

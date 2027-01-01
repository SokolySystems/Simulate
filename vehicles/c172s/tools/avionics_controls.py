# /// script
# requires-python = ">=3.12,<3.13"
# dependencies = ["numpy==2.5.5", "usd-core==26.11"]
# ///
"""Place the switches of the buses, the dimmers of the lights, the keys, knobs and lamps of
N642SP's avionics and the switches they have on the pilot's wheel and on the panel in
`cockpit/controls.json`.

The simulator names the switches and the dimmers, and a set of avionics names its controls and
reads them. The tables here say which part of the panel each one is. Where it stands, how large it
is and which way it faces is measured on that part of the model as `build_detail.py` wrote it. With
--check nothing is written, and a file that does not belong to the model is an error.
"""

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
from pxr import Usd, UsdGeom

import panel_pick

VEHICLE = Path(__file__).resolve().parents[1]
OUTPUT = VEHICLE / "cockpit/controls.json"
PANEL = "/C172/Cabin/InstrumentPanel/"
AVIONICS = PANEL + "Avionics/"
WHEEL = "/C172/Cabin/Controls/Pilot/"
CLICK = round(math.tau / 24, 6)  # Turn of a knob by one click, assumed.
PUSH = .001  # Travel of a key or of a pushed knob in metres, assumed.
PIN = .0015  # The pin of a rocker behind its middle in metres, assumed.
TRIM = 8.  # How far the trim paddles rock to either end in degrees, assumed.
FACE = -.010  # The front of a bezel, in the frame of its unit.
DIMMED = 270.  # Turn of a dimmer from dark to its stop in degrees, assumed.

# Name of a switch both tails have, its part, and how far its upper end comes out of the panel when
# it is off, in degrees, assumed: the model has them drawn on. The master then lies as far the other
# way, and of the avionics switch that land lies along the panel which was pressed.
SWITCHES = [
    ("elec.battery", "MasterBattery", 20.), ("elec.alternator", "MasterAlternator", 20.),
    ("elec.avionics", "AvionicsSwitch", 8.),
]

# Name of a dimmer both tails have and its part. That the dot before RADIO LT stands for the end of
# the knob and the ring before PANEL LT for its skirt is assumed: both turn about one axle.
DIMMERS = [("elec.lighting.radio", "RadioDimmer"), ("elec.lighting.panel", "PanelDimmer")]

# Name of a knob, its part, and whether it is pushed as well.
KNOBS = {
    "MainDisplay": [
        ("left_large", "KnobLeft/Outer", None), ("left_small", "KnobLeft/Inner", "left_push"),
        ("pages_large", "KnobRight/Outer", None), ("pages_small", "KnobRight/Inner", "pages_push"),
    ],
    "ModeController": [
        ("heading", "HeadingKnob", "heading_push"),
        ("selected_altitude", "AltitudeKnob", "selected_altitude_push"),
    ],
    "StandbyDisplay": [("setting", "SettingKnob", "setting_push")],
    "Navigator": [
        ("volume", "VolumeKnob", "volume_push"), ("tuning_large", "TuningKnob/Outer", None),
        ("tuning_small", "TuningKnob/Inner", "tuning_push"),
    ],
    "SecondRadio": [
        ("volume", "VolumeKnob", "volume_push"), ("tuning_large", "TuningKnob/Outer", None),
        ("tuning_small", "TuningKnob/Inner", "tuning_push"),
    ],
    "AudioPanel": [
        ("audio_large", "VolumeKnob/Outer", None), ("audio_small", "VolumeKnob/Inner", "audio_push"),
    ],
}
KEYS = {
    "MainDisplay": [
        ("nearest", "Nearest"), ("direct_to", "DirectTo"), ("menu", "Menu"), ("back", "Back"),
    ],
    "ModeController": [
        ("approach_mode", "Approach"), ("nav_mode", "Navigation"), ("heading_mode", "Heading"),
        ("track_mode", "Track"), ("autopilot", "Autopilot"), ("level", "Level"),
        ("director", "FlightDirector"), ("yaw_damper", "YawDamper"),
        ("airspeed_mode", "Airspeed"), ("vertical_nav_mode", "VerticalNavigation"),
        ("vertical_speed_mode", "VerticalSpeed"), ("altitude_mode", "Altitude"),
    ],
    "StandbyDisplay": [("power", "Power")],
    "Navigator": [("home", "Home"), ("direct_to", "DirectTo")],
    "SecondRadio": [
        ("monitor", "Monitor"), ("upper_soft", "Com"), ("lower_soft", "Nav"), ("transfer", "Swap"),
        ("menu", "Menu"),
    ],
    "Transponder": [
        ("on", "On"), ("standby", "Standby"), ("altitude", "Altitude"), ("ident", "Ident"),
        ("off", "Off"), ("vfr", "Vfr"), ("function", "Function"), ("cursor", "Cursor"),
        ("clear", "Clear"), ("enter", "Enter"),
        *((f"digit_{digit}", f"Digit{digit}") for digit in range(10)),
    ],
    "AudioPanel": [
        ("marker", "MarkerMute"), ("hear_com1", "Com1"), ("hear_com2", "Com2"),
        ("hear_nav1", "Nav1"), ("hear_nav2", "Nav2"),
        ("telephone", "Music"),  # By the handset on it alone.
        ("music1", "Music1"), ("music2", "Music2"), ("squelch", "Squelch"),
        ("mic_com1", "Mic1"), ("mic_com2", "Mic2"), ("play", "Play"), ("hear_auxiliary", "Aux"),
        ("intercom_pilot", "Pilot"), ("intercom_copilot", "Copilot"),
        ("intercom_passengers", "Passengers"), ("speaker", "Speaker"),
    ],
}
# The lamps. Those above a key are called as the key is.
LAMPS = {
    "ModeController": KEYS["ModeController"],
    "AudioPanel": [
        *KEYS["AudioPanel"],
        ("marker_outer", "MarkerOuter"), ("marker_middle", "MarkerMiddle"),
        ("marker_inner", "MarkerInner"),
        *((f"scale_{bar}", f"Scale{bar}") for bar in range(1, 9)),
    ],
}


def short(values):
    """Numbers short enough to read, without a negative zero."""
    return [round(float(v), 6) + 0. for v in values]


class Part:
    """A part of the panel, with others that belong to it: its place in the aircraft and their
    extent about that."""

    def __init__(self, stage, path, *others):
        self.path = path
        mesh, points, to_model = self.mesh(stage, path)
        self.axes, self.origin = to_model[:3, :3], to_model[3, :3]
        self.corners = points[mesh.GetFaceVertexIndicesAttr().Get()]
        self.counts = np.array(mesh.GetFaceVertexCountsAttr().Get())
        self.points = np.concatenate([points] + [self.mesh(stage, other)[1] for other in others])
        self.measure()

    @staticmethod
    def mesh(stage, path):
        """A mesh, its points in the model and where it is there."""
        mesh = UsdGeom.Mesh(stage.GetPrimAtPath(path))
        if not mesh:
            raise ValueError(f"{path} is not a part of the model")
        to_model = np.array(UsdGeom.XformCache().GetLocalToWorldTransform(mesh.GetPrim()))
        points = np.array(mesh.GetPointsAttr().Get(), dtype=float)
        return mesh, points @ to_model[:3, :3] + to_model[3, :3], to_model

    def measure(self):
        local = (self.points - self.origin) @ self.axes.T
        self.low, self.high = local.min(axis=0), local.max(axis=0)

    def ways(self):
        """The ways that the faces look, from the one that the least of their area does."""
        if set(self.counts) != {3}:
            raise ValueError(f"{self.path} is not made of triangles")
        a, b, c = self.corners.reshape(-1, 3, 3).transpose(1, 0, 2)
        faces = np.cross(b - a, c - a)
        area = np.linalg.norm(faces, axis=1)
        solid = area > 1e-12
        lean = faces[solid].T @ (faces[solid] / area[solid, None])
        share, ways = np.linalg.eigh(lean)
        return share, ways.T

    def square_up(self):
        """Take the axes of a part made of boxes from its faces, where it leans in the frame it is
        written in: most of their area looks out at the hand, and the least up and down."""
        _, (up, _, into) = self.ways()
        up, into = up * np.sign(up[2]), into * np.sign(into[1])
        self.axes = np.array([np.cross(into, up), into, up])
        self.origin = (self.points.min(axis=0) + self.points.max(axis=0)) / 2
        self.measure()

    def find_axle(self):
        """Take the axes of a part turned on a lathe from its faces, where it leans in the frame it
        is written in: as much of their area looks one way across the axle as another."""
        (least, middle, most), ways = self.ways()
        into = ways[0 if middle - least > most - middle else 2]
        into = into * np.sign(into[1])
        right = np.cross(into, (0., 0., 1.))
        right /= np.linalg.norm(right)
        self.axes = np.array([right, into, np.cross(right, into)])
        self.measure()
        self.origin = self.middle()
        self.measure()

    def into(self):
        """The direction into the panel, about which a turn is clockwise for the crew."""
        return self.axes[1]

    def middle(self):
        return self.origin + (self.low + self.high) / 2 @ self.axes

    def touch(self):
        """The box a hand finds: right, up and out of the panel."""
        right, into, up = self.axes
        half = (self.high - self.low) / 2
        return [{"centre": short(self.middle()),
                 "axes": [short(right), short(up), short(-into)],
                 "half": short(half[[0, 2, 1]])}]

    def motion(self, kind, axis, travel):
        return [{"type": kind, "origin": short(self.origin), "axis": short(axis), "travel": travel}]

    def pressed(self):
        return self.motion("slide", self.into(), {"out": 0., "in": PUSH})


def lower_case(unit):
    """The name of a unit for the avionics: `MainDisplay` is `main_display`."""
    return "".join("_" + c.lower() if c.isupper() else c for c in unit).lstrip("_")


def switches(stage):
    """Each rocks about a pin that points to the right for the crew."""
    for name, path, throw in SWITCHES:
        part = Part(stage, PANEL + "Surround/" + path)
        motion = panel_pick.toggle(stage.GetPrimAtPath(part.path), ("off", "on"))
        assert abs(motion["travel"]["off"]-math.radians(throw)) < 1.e-8
        yield {"id": name, "panel": "electrics", "prims": {"moving": [part.path]},
               "touch": panel_pick.thumb(part, motion), "motion": [motion]}


def dimmers(stage):
    """Each turns about the axle of its knob, and clockwise for the crew gives more light."""
    for name, path in DIMMERS:
        part = Part(stage, PANEL + "Surround/" + path)
        part.find_axle()
        travel = {"least": 0., "most": round(math.radians(DIMMED), 6)}
        yield {"id": name, "panel": "electrics", "prims": {"moving": [part.path]},
               "touch": part.touch(), "motion": part.motion("turn", part.into(), travel)}


def pilots_wheel(stage):
    """What the flight controls move and the switches of the wheel are on."""
    prim = stage.GetPrimAtPath(WHEEL + "ControlWheel")
    to_model = np.array(UsdGeom.XformCache().GetLocalToWorldTransform(prim))
    joints = []
    while channel := prim.GetAttribute(f"sim:control{len(joints)}:channel"):
        origin, axis, travel, rest, slides = (
            prim.GetAttribute(f"sim:control{len(joints)}:{name}").Get()
            for name in ("origin", "axis", "perUnit", "rest", "slides"))
        if rest:
            raise ValueError("the wheel is not modelled at neutral")
        joints.append({"channel": channel.Get(), "type": "slide" if slides else "turn",
                       "origin": short(np.array(origin) @ to_model[:3, :3] + to_model[3, :3]),
                       "axis": short(np.array(axis) @ to_model[:3, :3]),
                       "travel": {"least": -travel, "most": travel}})
    return {"id": "pilots_wheel", "joints": joints}


def trim_paddles(stage):
    """Both halves rock together about a pin across them. Nose down is their upper end, which is
    the forward one as well, and nose up the lower, assumed: the ends are not marked."""
    ribs = WHEEL + "Charcoal"
    ink = WHEEL + "PaddleInk"
    # The rocker is much wider than it is long. The housing has the
    # unambiguous long edge and defines forward even on the inclined cap.
    housing = Part(stage, WHEEL + "RockerBase")
    housing.square_up()
    paddles = Part(stage, WHEEL + "HardRubber", ribs, ink)
    # Split the top face only. The sidewalls and moving plunger do not
    # make either half any larger when viewed nearly edge on at full roll.
    contact = Part(stage, ribs, ink)
    for item in (paddles, contact):
        item.origin, item.axes = housing.origin, housing.axes
        item.measure()
    right, into, up = housing.axes
    pin = short(paddles.middle() + PIN * into)
    carrier = "pilots_wheel"
    for name, end in (("trim_up", -1), ("trim_down", 1)):
        [touch] = contact.touch()
        touch["half"][1] = round(touch["half"][1] / 2, 6)
        touch["centre"] = short(contact.middle() + end * touch["half"][1] * up)
        turn = {"out": 0., "in": round(-end * math.radians(TRIM), 6)}
        # They are one part, which takes the motion of either from the second.
        yield {"id": f"yoke.{name}", "avionics": True, "carried_by": [carrier],
               "prims": {"moving": [paddles.path, ribs, ink]}, "touch": [touch],
               "motion": [{"type": "turn", "origin": pin, "axis": short(right), "travel": turn}]}
        carrier = f"yoke.{name}"


def yoke(stage):
    """What the avionics call the yoke: the switches on the pilot's wheel, and the button for a
    go-around, which this aircraft has on the panel."""
    button = Part(stage, WHEEL + "Red")
    yield {"id": "yoke.disconnect", "avionics": True, "carried_by": ["pilots_wheel"],
           "prims": {"moving": [button.path]}, "touch": button.touch(), "motion": button.pressed()}
    yield from trim_paddles(stage)
    plunger, cap, ring = (PANEL + "Surround/GoAround" + name for name in ("Plunger", "Cap", "Ring"))
    button = Part(stage, plunger, cap, ring)
    yield {"id": "yoke.go_around", "avionics": True, "prims": {"moving": [plunger, cap]},
           "touch": button.touch(), "motion": button.pressed()}


def standalone(placed):
    """The same metal without an installed deck. Two contacts under one thumb."""
    disconnect, aft, forward, around = placed
    for part, name in ((disconnect, "autopilot_disconnect"), (around, "go_around")):
        [stroke] = part["motion"]
        yield {"id": f"button.{name}.left", "panel": "flight", "fallback_for": [part["id"]],
               "carried_by": part.get("carried_by", []), "prims": part["prims"],
               "touch": part["touch"], "motion": [{**stroke, "travel": {
                   "released": 0., "pressed": stroke["travel"]["in"]}}]}
    names = ["nose_up", "nose_down"]
    contacts = (aft, forward)
    travel = {name: item["motion"][0]["travel"]["in"] for name, item in zip(names, contacts)}
    yield {"id": "switch.pitch_trim.left", "panel": "flight",
           "fallback_for": [item["id"] for item in contacts],
           "pair": {"button": "switch.pitch_trim_arm.left", "places": names},
           "carried_by": aft["carried_by"], "prims": aft["prims"],
           "touch": [item["touch"][0] for item in contacts],
           "motion": [{**aft["motion"][0], "travel": {"neutral": 0., **travel}}]}


def pitch_wheel(stage):
    """The front of the wheel rolled up, towards the printed DN, counts as positive."""
    wheel = Part(stage, AVIONICS + "ModeController/PitchWheel")
    motion = wheel.motion("turn", -wheel.axes[0], {"step": CLICK})
    # A hand finds no more of it than stands out of the bezel.
    unit = Part(stage, AVIONICS + "ModeController/Bezel")
    behind = (wheel.origin - unit.origin) @ unit.into() - FACE
    chord = math.sqrt(wheel.high[2] ** 2 - behind ** 2)
    wheel.low[2], wheel.high[2], wheel.high[1] = -chord, chord, -behind
    return {"id": "mode_controller.nose_wheel", "avionics": True, "prims": {"moving": [wheel.path]},
            "touch": wheel.touch(), "motion": motion}


def avionics(stage):
    for unit, keys in KEYS.items():
        name = lower_case(unit)
        for turned, path, pushed in KNOBS.get(unit, ()):
            part = Part(stage, f"{AVIONICS}{unit}/{path}")
            entry = {"id": f"{name}.{turned}", "avionics": True}
            if pushed:
                push = f"{name}.{pushed}"
                yield {"id": push, "avionics": True, "motion": part.pressed()}
                entry |= {"push": push, "carried_by": [push]}
            turns = {"step": CLICK}
            if entry["id"] == "navigator.volume":
                # Some installations provide a bounded volume knob in lieu of an encoder.
                stop = round(math.radians(DIMMED / 2), 6)
                turns.update(least=-stop, most=stop)
            yield entry | {"prims": {"moving": [part.path]}, "touch": part.touch(),
                           "motion": part.motion("turn", part.into(), turns)}
        for key, path in keys:
            part = Part(stage, f"{AVIONICS}{unit}/Keys/{path}")
            motion = part.pressed()
            if name == "navigator" and key == "home":
                motion[0]["travel"].update(released=0., pressed=PUSH)
            yield {"id": f"{name}.{key}", "avionics": True, "prims": {"moving": [part.path]},
                   "touch": part.touch(), "motion": motion}
    yield pitch_wheel(stage)


def lamps(stage):
    """Every lamp of the model under the name that the avionics light it by."""
    entries = [{"id": f"{lower_case(unit)}.{name}", "prims": [f"{AVIONICS}{unit}/Lamps/{path}"]}
               for unit, named in LAMPS.items() for name, path in named]
    parts = {str(prim.GetPath()) for prim in stage.Traverse()
             if prim.GetAttribute("sim:partRole").Get() == "panel_lamp"}
    if odd := parts.symmetric_difference(prim for entry in entries for prim in entry["prims"]):
        raise ValueError(f"{sorted(odd)} are not both lamps of the model and named here")
    return entries


def document():
    """The file, with one control, carrier or lamp on a line."""
    shared, glass = (Usd.Stage.Open(str(VEHICLE / "usd" / name))
                     for name in ("c172s_detail.usdc", "n642sp_panel.usdc"))
    original = Usd.Stage.Open(str(VEHICLE / "usd" / "n172sp_panel.usdc"))
    fittings = panel_pick.contacts((shared, glass, original), Part)
    thumb = list(yoke(shared))
    lists = {"carriers": [pilots_wheel(shared)],
             "fittings": [panel_pick.flaps(shared, Part), panel_pick.trim_wheel(shared, Part),
                          *fittings, *standalone(thumb)],
             "controls": [*switches(shared), *dimmers(shared), *avionics(glass), *thumb],
             "lamps": lamps(glass)}
    text = '{\n  "schema_version": 1'
    for name, entries in lists.items():
        lines = ",\n".join("    " + json.dumps(entry) for entry in entries)
        text += f',\n  "{name}": [\n{lines}\n  ]'
    return text + "\n}\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Change nothing, fail if the file is not of the model")
    text = document()
    if parser.parse_args().check:
        if not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != text:
            sys.exit(f"{OUTPUT} does not belong to the layers of the model")
    else:
        OUTPUT.parent.mkdir(exist_ok=True)
        OUTPUT.write_text(text, encoding="utf-8", newline="\n")

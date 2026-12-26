"""Check the 172S control, auxiliary-hand and engine-window interfaces after composition."""

import numpy as np
from pxr import UsdGeom

from cabin_stations import PANEL_FRAME, PITCH_DEG, direction, to_model

ROOT = "/C172/Cabin/InstrumentPanel/"
# The handoff gives formed panel coordinates, before the panel and cabin mounts.
ORIGIN = [.38494475, .6022803798523253, -.10526262999055992]
AXIS = [.999682201376875, .02517716006460065, -.001267620355920747]
HANDS = (
    ("FuelLeft", -.449, .59755, .140),
    ("FuelRight", -.463, .59690, .140),
    ("OilTemp", -.449, .59755, .075),
    ("OilPressure", -.463, .59690, .075),
    ("Egt", -.394, .59755, .140),
    ("Flow", -.408, .59690, .140),
    ("Suction", -.394, .59755, .075),
    ("Amps", -.408, .59690, .075),
    ("Peak", -.394, .59625, .140),
)
# Dimensions in millimetres. Both switched letters occupy a single warning window.
WINDOWS = (
    ("Environment", "environment", -401, 597.70, 210.8, 38, 7),
    ("Time", "time", -401, 597.70, 201, 38, 11),
    ("Auxiliary/Tach", "tach", -137, 598.80, 16.5, 20, 5.2),
    ("Hours", "hours", 364, 600., 126, 39, 9),
    ("Placards/CautionFuel", "fuel", -142, 599.86, 278, 32, 4.6),
    ("Placards/CautionOil", "oil", -113, 599.86, 278, 23, 4.6),
    ("Placards/CautionVac", "vacuum", -91, 599.86, 278, 18, 4.6),
    ("Placards/CautionVolts", "volts", -71, 599.86, 278, 18, 4.6),
)


def require(ok, name):
    if not ok:
        raise ValueError(f"invalid 172S panel interface at {name}")


def near(actual, expected):
    return actual is not None and np.allclose(actual, expected, atol=1e-7, rtol=0.)


def lid(stage):
    """The exporter turns this identity parent. The renderer turns each leaf individually."""
    root = stage.GetPrimAtPath(ROOT+"GloveBoxLid")
    require(root and root.IsA(UsdGeom.Xform) and not UsdGeom.Xformable(root).GetOrderedXformOps(),
            "GloveBoxLid")
    require({p.GetName() for p in root.GetChildren()} == {"Lid", "LidHinge", "Lock", "Catch"},
            root.GetPath())
    for p in root.GetChildren():
        name = p.GetPath()
        require(p.IsA(UsdGeom.Mesh) and not UsdGeom.Xformable(p).GetOrderedXformOps(), name)
        require(p.GetAttribute("sim:partRole").Get() == "cockpit_control", name)
        require(not p.HasAttribute("sim:control1:channel"), name)
        for field, expected in (("channel", "glove_box"), ("origin", to_model(PANEL_FRAME + ORIGIN)),
                                ("axis", direction(AXIS)), ("perUnit", 1.797422666954443),
                                ("rest", 0.), ("slides", False)):
            value = p.GetAttribute("sim:control0:"+field).Get()
            ok = value == expected if isinstance(expected, (str, bool)) else near(value, expected)
            require(ok, f"{name} {field}")


def local_mesh(stage, name, role, center):
    p = stage.GetPrimAtPath(ROOT+name)
    require(p and p.IsA(UsdGeom.Mesh) and p.GetAttribute("sim:partRole").Get() == role, name)
    require(not p.HasAttribute("sim:control0:channel"), name)
    require(near(p.GetAttribute("xformOp:translate").Get(), to_model(PANEL_FRAME+center)), name)
    require(near(p.GetAttribute("xformOp:rotateX").Get(), PITCH_DEG), name)
    return p, np.asarray(UsdGeom.Mesh(p).GetPointsAttr().Get())


def verify_panel_motion(stage, tail):
    """Keep channel numbers in lockstep with loader/cockpit.rs and the clock readouts."""
    lid(stage)
    aux = stage.GetPrimAtPath(ROOT+"Auxiliary")
    if tail != "n172sp":
        require(not aux, tail)
        return
    require({p.GetName() for p in aux.GetChildren()} == {name for name, *_ in HANDS} | {"Tach"}, tail)
    for channel, (name, x, y, z) in enumerate(HANDS, start=116):
        p, a = local_mesh(stage, "Auxiliary/"+name, "instrument_needle", [x, y, z])
        require(p.GetAttribute("sim:needleChannel").Get() == channel, name)
        _, depth, reach = a.T
        require(near(depth.min(), -.0001) and near(depth.max(), .0001), name)
        if channel in (116, 118):
            # Each pair sweeps in parallel planes, with the narrower clearance at the hubs.
            right_name = "FuelRight" if name == "FuelLeft" else "OilPressure"
            right = stage.GetPrimAtPath(ROOT+"Auxiliary/"+right_name)
            dz = p.GetAttribute("xformOp:translate").Get()-right.GetAttribute("xformOp:translate").Get()
            require(near(np.dot(dz, direction([0., 1., 0.])), .00065), name)
        if name == "Peak":
            require(reach.min() > .020, name)
        else:
            require(near(reach.max(), .0228) and reach.min() <= 0, name)
    uv = np.array([[0, 1], [1, 1], [1, 0], [0, 0]])
    for name, source, x, y, z, width, height in WINDOWS:
        p, a = local_mesh(stage, name, "display_surface", .001*np.array([x, y, z]))
        require(p.GetAttribute("sim:receiver").Get() == source, name)
        require(p.GetAttribute("sim:instrumentProfile").Get() == "engine-window", name)
        require(not any(p.HasAttribute("sim:"+key) for key in ("inkEdges", "placard")), name)
        st = UsdGeom.PrimvarsAPI(p).GetPrimvar("st")
        require(st.GetInterpolation() == "vertex" and near(st.Get(), uv), name)
        corners = np.column_stack([(uv[:, 0]-.5)*width, np.zeros(4), (.5-uv[:, 1])*height])
        require(a.shape == (4, 3) and near(a, .001*corners), name)

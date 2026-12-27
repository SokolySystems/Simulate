"""Locate cabin subassemblies in the 172S factory station frame, metres."""

from pathlib import PurePosixPath

import cabin_grid
from stations import FIREWALL_Y, INCH
import numpy as np
from surfaces import X, Y, Z


def station(inches):
    """Distance along the cabin axis, positive forward."""
    return FIREWALL_Y - inches * INCH


# Section 6, fig 6-4. Z is measured normal to the factory waterline.
# Survey floor −399 ±29 mm, about an inch below the lower door seam.
FLOOR = -.400
CEILING = FLOOR + 48 * INCH
# Section through the one-piece rear pane at FS105, from the skin loft.
BAGGAGE_FLOOR = .5831 - 34 * INCH
HEADER = cabin_grid.header()
# The structural member is FS 16.66. The seven rack units and pedestal
# put the pilot-facing sheet 16 mm aft of it. Retain the local panel
# tool's screw height (−20.29 mm) and the drilled spacing of both tails.
PANEL = np.array([-.003, station(16.66) - .016, FLOOR + .5675])
PANEL_FRAME = PANEL - .6064 * Y + .02029 * Z
TRACK_Y = station(16.66) - .6064
FLOOR_FRAME = TRACK_Y * Y + (FLOOR + .581) * Z
# Local forming tool for the deck. The centre washer is 348 mm
# above the centre screw, with the compass on the same mounting.
DECK = (PANEL[1] + .0286 - .7155) * Y + (PANEL[2] + .348 - .439) * Z
PANEL_ADVANCE = PANEL_FRAME[1]
RISE = PANEL_FRAME[2]


def carpet(y):
    """Top face through the parallel seat tracks and up to the FS90 riser."""
    return np.interp(y, [station(90), station(80), station(76), station(65.33)],
                     [BAGGAGE_FLOOR-.024, FLOOR+.036, FLOOR+.0148, FLOOR])


def tread_centre(seat, side):
    """Middle grip row in the photographed state. Copilot left is inferred."""
    port = seat == 0
    if side < 0:
        return np.array([-.316 if port else .156, .914, FLOOR+.182])
    return np.array([-.163,.933,FLOOR+.183] if port else [.318,.937,FLOOR+.180])


def locate_panel(assembly):
    """Carry the equipment, its local frames and articulated pivots together."""
    advance = PANEL_FRAME
    for key, mesh in assembly.meshes.items():
        if not key.startswith(("Cabin/InstrumentPanel/", "Cabin/Controls/")):
            continue
        # Avionics are assembled in their own mounting frames. Screens,
        # key pivots and knob origins stay local to the published unit.
        if key.startswith("Cabin/InstrumentPanel/Avionics/"):
            continue
        # Rudder torque tubes and brake pickups are in station space.
        if key.startswith(("Cabin/Controls/LeftPedals/", "Cabin/Controls/RightPedals/")):
            continue
        if "/GlareShield/Compass/" in key:
            assembly.origins[key] = PANEL_FRAME - .004*Y - .0019*Z + .001*X
        elif "/GlareShield/" in key:
            assembly.origins[key] = DECK
        elif key in assembly.origins:
            assembly.origins[key] = assembly.origins[key] + advance
        elif key.rpartition("/")[0] not in assembly.origins:
            for points in mesh.points:
                points += advance
        material, role, joints, label = assembly.metadata[key]
        shifted = [(ch, origin + advance, axis, slope, slide)
                   for ch, origin, axis, slope, slide in joints]
        assembly.metadata[key] = material, role, shifted, label


# Symmetric cabin network solution, net/install/frame.json. The two off-axis
# rotations and lateral shift in the unconstrained fit are not installed.
_C, _S = .9999281438537786, -.011987790836386809
ROTATION = np.array([[1., 0., 0.], [0., _C, -_S], [0., _S, _C]])
TRANSLATION = np.array([0., -.00017174270729476332, -.015558215084234528])
PITCH_DEG = np.degrees(np.arctan2(_S, _C))


def direction(v):
    """Rotate survey vectors, including normals and hinge axes, into aircraft axes."""
    return np.asarray(v) @ ROTATION.T


def to_model(p):
    """Install a point or array of survey points (metres)."""
    return direction(p) + TRANSLATION


def to_survey(p):
    """Express fixed metal in the forming tool's coordinates for a shared edge."""
    return (np.asarray(p) - TRANSLATION) @ ROTATION


def survey_y(model_y, survey_z):
    """Intersect a fixed station with a survey height, e.g. on a rail flange."""
    return (model_y - TRANSLATION[1] - ROTATION[1, 2]*survey_z) / ROTATION[1, 1]


def installed_carpet(y):
    """Height of the finished floor at a fixed airframe station."""
    z = carpet(y)
    for _ in range(3):
        u = to_survey([0., y, z])[1]
        z = to_model([0., u, carpet(u)])[2]
    return z


# These pieces are generated in station coordinates. A return joining a
# moving and a stationary edge gets its two lands in the same space first.
_FIXED = {
    "Frame": {"DoorBinding", "DoorFrame", "JambWelt", "JambRoll", "SealStitch",
              "FrameRivets", "JambFacing", "JambSeal", "HingeReturn", "StrikePlate",
              "LatchThroat", "QuarterApron", "RearPost", "StrikeFixings"},
    "WindowReveals/Windscreen": {"FootSeal", "HeaderReturn", "HeaderFelt",
                                  "PostFlange", "PostSeal", "PostCrown", "RootSeal"},
    "Lining": {"Sills", "Welt", "WeltStitch", "Threshold", "SillRiser", "HingeStile", "HingeBead",
               "WindowTaupe", "JambToe", "SillFixings"},
    "Baggage": {"Jamb", "Binding"},
}


def surveyed(key):
    """Door leaves inherit the exterior hinge. Structural edges stay on station."""
    if not key.startswith("Cabin/") or key.startswith(
            ("Cabin/Structure/", "Cabin/WindowReveals/QuarterLights/")):
        return False
    for group, fixed in _FIXED.items():
        root = "Cabin/" + group + "/"
        if key.startswith(root):
            return key[len(root):].split("/", 1)[0] not in fixed
    return True


def write_installed(assembly):
    """Export one rigid installation after all survey-space layout and lettering."""
    from pxr import Gf, UsdGeom

    static = []
    for key, mesh in assembly.meshes.items():
        if not surveyed(key) or key.startswith("Cabin/InstrumentPanel/Avionics/"):
            # Avionics already inherit their installed rack mounts.
            continue
        material, role, joints, label = assembly.metadata[key]
        # An analog display can itself own a recessed well. A descendant
        # inherits its installed basis even through an intermediate scope.
        if any(str(parent) in assembly.meshes for parent in PurePosixPath(key).parents):
            continue
        if not joints:
            static.append(key)
            continue
        # The runtime composes these commands in aircraft coordinates.
        # Keep an identity rest matrix and express the entire screw axis there.
        if key in assembly.origins:
            raise ValueError(f"articulated mesh has a second local frame: {key}")
        mesh.points = [to_model(p) for p in mesh.points]
        mesh.normals = [direction(n) for n in mesh.normals]
        installed = [(ch, to_model(p), direction(v), gain, slide)
                     for ch, p, v, gain, slide in joints]
        assembly.metadata[key] = material, role, installed, label

    assembly.write()
    # Keep local coordinates, normals, texture axes and display UVs together.
    for key in static:
        prim = assembly.stage.GetPrimAtPath("/C172/" + key)
        mount = UsdGeom.Xformable(prim)
        if key in assembly.origins:
            origin = to_model(assembly.origins[key])
            UsdGeom.XformCommonAPI(prim).SetTranslate(Gf.Vec3d(*origin))
        else:
            mount.AddTranslateOp().Set(Gf.Vec3d(*TRANSLATION))
        mount.AddRotateXOp(UsdGeom.XformOp.PrecisionDouble).Set(float(PITCH_DEG))

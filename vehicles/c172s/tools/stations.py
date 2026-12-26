"""172S structural landmarks in the generic USD frame (+Y forward, +Z up), metres."""

from math import atan2, sqrt

from pxr import Gf, Sdf
from wing_data import BREAK, spars

# The inherited unswept wing at LEMAC, the registration point used by
# sim-maplibre::StructuralDatum. See ../geometry/landmarks.json (POH 6-1 and 6-9).
INCH = 0.0254
WING_Y = 0.44942
FIREWALL_Y = WING_Y + 25.90 * INCH
DISC_Y = FIREWALL_Y + 38.4 * INCH
NOSE_Y = FIREWALL_Y + 6.8 * INCH
MAIN_Y = FIREWALL_Y - 58.2 * INCH
THRUST_Z = 0.055

# POH Fig 1-1 and 6-9. The published track is on the ground.
# Free BOGEY heights are per leg. See design/visual.md for the static solution.
TRACK_HALF = 50.25 * INCH
NOSE_RADIUS = .1775
MAIN_RADIUS = .2223
NOSE_AXLE = (0.0, NOSE_Y, -1.036)
MAIN_PARK_Z = -.8527
MAIN_STROKE = .033
MAIN_FREE_Z = MAIN_PARK_Z - MAIN_STROKE
GROUND_Z = (NOSE_AXLE[2] - NOSE_RADIUS, MAIN_FREE_Z - MAIN_RADIUS, MAIN_FREE_Z - MAIN_RADIUS)
# IPC 32-10-00. Rigid equivalent chord from the sill to the inboard axle boss.
SILL_X, SILL_Z = .486, -.510
BOSS = .132
RUN = TRACK_HALF - BOSS - SILL_X
DROP = SILL_Z - MAIN_PARK_Z
FREE_RUN = sqrt(RUN**2 + DROP**2 - (DROP + MAIN_STROKE)**2)
FREE_HALF = SILL_X + FREE_RUN + BOSS
SWING = atan2(DROP + MAIN_STROKE, FREE_RUN) - atan2(DROP, RUN)
# Lift strut centre on the lower skin and the adjacent tie-down, per half-wing.
STRUT_X, STRUT_Y = BREAK, spars.strut_y
TIE_X, TIE_Y, TIE_Z = 2.473, .231, .541


def main_axle(side):
    """Spring fabrication datum before airframe_map adds its 170 mm rise."""
    return (side * TRACK_HALF, MAIN_Y, MAIN_PARK_Z - .170)


def free_axle(side):
    """Unloaded S wheel mount in final aircraft coordinates, metres."""
    return (side * FREE_HALF, MAIN_Y, MAIN_FREE_Z)


def place(stage):
    """Translate the mounts, retaining all inherited rotations and their order."""
    for path, xyz in (
        ("Powerplant/PropellerHub", (0.0, DISC_Y - 0.050, THRUST_Z)),
        ("Powerplant/PropellerDiscMount", (0.0, DISC_Y, THRUST_Z)),
        ("LandingGear/NoseWheel", NOSE_AXLE),
        ("LandingGear/WheelLeft", free_axle(-1)),
        ("LandingGear/WheelRight", free_axle(1)),
    ):
        mount = stage.OverridePrim("/C172/" + path)
        if path.startswith("LandingGear/"):
            # Signed spring levers already use the length of sim:hingeAxis.
            # Wheel mounts use +X with the unloaded rolling radius in metres.
            r = NOSE_RADIUS if "Nose" in path else MAIN_RADIUS
            mount.CreateAttribute("sim:hingeAxis", Sdf.ValueTypeNames.Double3).Set(Gf.Vec3d(r, 0, 0))
        mount.CreateAttribute("xformOp:translate", Sdf.ValueTypeNames.Double3).Set(Gf.Vec3d(*xyz))

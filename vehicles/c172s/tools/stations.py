"""172S structural landmarks in the generic USD frame (+Y forward, +Z up), metres."""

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

# S-model FDM BOGEY contacts and the nominal radii used on the bare-wheel mesh.
GROUND_Z = THRUST_Z - 51.1811 * INCH
# Lift strut centre on the lower skin and the adjacent tie-down, per half-wing.
STRUT_X, STRUT_Y = BREAK, spars.strut_y
TIE_X, TIE_Y, TIE_Z = 2.473, .231, .541
TRACK_HALF = 50.25 * INCH
NOSE_RADIUS = 0.1803
MAIN_RADIUS = 0.2223
NOSE_AXLE = (0.0, NOSE_Y, GROUND_Z + NOSE_RADIUS)


def main_axle(side):
    return (side * TRACK_HALF, MAIN_Y, GROUND_Z + MAIN_RADIUS)


def place(stage):
    """Translate the mounts, retaining all inherited rotations and their order."""
    for path, xyz in (
        ("Powerplant/PropellerHub", (0.0, DISC_Y - 0.050, THRUST_Z)),
        ("Powerplant/PropellerDiscMount", (0.0, DISC_Y, THRUST_Z)),
        ("LandingGear/NoseWheel", NOSE_AXLE),
        ("LandingGear/WheelLeft", main_axle(-1)),
        ("LandingGear/WheelRight", main_axle(1)),
    ):
        mount = stage.OverridePrim("/C172/" + path)
        mount.CreateAttribute("xformOp:translate", Sdf.ValueTypeNames.Double3).Set(Gf.Vec3d(*xyz))

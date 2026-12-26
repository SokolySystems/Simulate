"""Locate cabin subassemblies in the 172S factory station frame, metres."""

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

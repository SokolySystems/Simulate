"""Locate cabin subassemblies in the 172S factory station frame, metres."""

from stations import FIREWALL_Y, INCH
from surfaces import Y, Z


def station(inches):
    """Distance along the cabin axis, positive forward."""
    return FIREWALL_Y - inches * INCH


# Sheet Y in the tooling coordinates, before any trim is installed.
PANEL_ADVANCE = station(16.66) - .6064
# Height from the seated controls, centre deck and cowl fit. Carry
# instrument and occupant frames together to preserve operating reach.
RISE = .115
COMPASS_SETBACK = -.002


def locate_panel(assembly):
    """Carry the equipment, its local frames and articulated pivots together."""
    advance = PANEL_ADVANCE * Y + RISE * Z
    for key, mesh in assembly.meshes.items():
        if not key.startswith(("Cabin/InstrumentPanel/", "Cabin/Controls/")):
            continue
        # Rudder torque tubes and brake pickups are in station space.
        if key.startswith(("Cabin/Controls/LeftPedals/", "Cabin/Controls/RightPedals/")):
            continue
        if "/GlareShield/Compass/" in key:
            for points in mesh.points:
                points += advance - COMPASS_SETBACK * Y - .004 * Z
        elif "/GlareShield/" in key:
            continue
        elif key in assembly.origins:
            assembly.origins[key] = assembly.origins[key] + advance
        elif key.rpartition("/")[0] not in assembly.origins:
            for points in mesh.points:
                points += advance
        material, role, joints, label = assembly.metadata[key]
        shifted = [(ch, origin + advance, axis, slope, slide)
                   for ch, origin, axis, slope, slide in joints]
        assembly.metadata[key] = material, role, shifted, label

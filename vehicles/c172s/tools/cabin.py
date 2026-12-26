"""Cabin furniture, aperture reveals, upholstery and the interior side of each door."""

import json
from pathlib import Path

from cabin_stations import survey_y
from seat_trim import seat_pair
import coaming
import side_trim
import baggage
import canopy
import footwell
import headliner
import numpy as np
from surfaces import X, Y, Z


def door(assembly, side):
    """Keep the complete movable trim below the exterior hinge root."""
    name = "Left" if side < 0 else "Right"
    return assembly.group(f"Airframe/Doors/{name}/Cabin")


def glazing(assembly, openings):
    """The inner seals follow the surveyed glass edges, in outward winding."""
    group = "Cabin/WindowReveals/Windscreen"
    canopy.windscreen(assembly.group(group), openings)
    # The two eyeball outlets were drawn in the instrument frame.
    from cabin_stations import PANEL_FRAME
    for name in ("DoorTrim", "Yoke", "AnodizedBlack", "HardRubber", "Alloy", "Retainer", "Brushed"):
        path = group + "/" + name
        if path in assembly.meshes:
            assembly.origins[path] = PANEL_FRAME - .006*Y


def side_walls(part, leaf, side, door):
    """Lower base of the fixed B pillar and the hinged glass latch."""
    axes = (Y, -X, Z)
    # Leave a running gap outside the rolled welt at the rear of the
    # card. The fixed pillar continues down to the inner sill flange.
    aft = -.627
    foot = .001*door.bottom
    top = .185
    front = survey_y(.001*door.rear - .005, top)
    part("DoorTrim").box(
        (side*.49225, (aft+front)/2, (foot+top)/2),
        (front-aft, .032, top-foot), .025, 4, axes, .007
    )
    # The hinged glass latch remains on the moving door, clear of its upholstery.
    leaf("AnodizedBlack").revolve(
        (side*.527, -.416, .254), -side*X,
        [(0, .0185), (.014, .0175), (.024, .0135), (.026, .010)], 20)
    leaf("Chrome").bar((side*.503, -.416, .254), (side*.501, -.355, .259), .005, 12)
    leaf("Yoke").box((side*.500, -.351, .260), (.024, .011, .012), .004, 3, axes, .002)


def interior(assembly, openings):
    part = assembly.group("Cabin/Lining")
    for side in (-1, 1):
        leaf = door(assembly, side)
        side_walls(part, leaf, side, side_trim.DoorSection(openings, side))
    footwell.build(assembly, part, openings)
    side_trim.build(assembly, openings)
    for side in (-1, 1):
        side_trim.quarter_panel(part, side)


def build(assembly, pilot_advance=0., deployed=False):
    path = Path(__file__).resolve().parents[1] / "design/station_openings.json"
    # Published station loops are in metres. Reconstruct the first glass
    # course from the same sill and jamb as the two halves of the skin.
    from skin_screen import wrap
    rims = json.loads(path.read_text())
    openings = {k: np.asarray(v) for k, v in rims.items() if isinstance(v, list)}
    sill = openings["sill"]
    tangent = []
    for side, hand in ((-1, "Left"), (1, "Right")):
        mirror = np.array([side, 1, 1])
        half = sill[len(sill)//2::side] * mirror
        tangent.append(wrap(half, openings["post"+hand]*mirror)[1]*mirror)
    openings["sillTangent"] = np.vstack((tangent[0][:0:-1], tangent[1]))
    glazing(assembly, openings)
    # The lower skin and roof can arrive on different revisions.
    lower = json.loads(path.with_name("baggage_flange.json").read_text())
    if lower["revision"] > rims["revision"]:
        openings["flangeBaggage"] = np.asarray(lower["flangeBaggage"])
    baggage.build(assembly, openings["flangeBaggage"])
    interior(assembly, openings)
    from cabin_fit import door_returns
    door_returns(assembly, openings)
    for side in (-1, 1):
        coaming.ledge(assembly.group("Cabin/Lining"), side, openings["sill"])
    seat_pair(assembly, True, pilot_advance)
    seat_pair(assembly, False)
    import windscreen_trim
    import cabin_frame
    windscreen_trim.build(assembly, openings, deployed)
    headliner.build(assembly)
    cabin_frame.build(assembly, openings)

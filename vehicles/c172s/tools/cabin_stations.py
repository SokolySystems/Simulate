"""Locate cabin subassemblies in the 172S factory station frame, metres."""

import numpy as np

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
        if "/GlareShield/Compass/" in key:
            for points in mesh.points:
                points += advance - COMPASS_SETBACK * Y - .004 * Z
        elif key.endswith("/Fascia/Shroud"):
            reshape(mesh, cheek)
        elif "/GlareShield/" in key:
            reshape(mesh, deck)
        elif key in assembly.origins:
            assembly.origins[key] = assembly.origins[key] + advance
        elif key.rpartition("/")[0] not in assembly.origins:
            for points in mesh.points:
                points += advance
        material, role, joints, label = assembly.metadata[key]
        shifted = [(ch, origin + advance, axis, slope, slide)
                   for ch, origin, axis, slope, slide in joints]
        assembly.metadata[key] = material, role, shifted, label


def course(points):
    """Carry the forward floor with the rails, fade out to the fixed rear doorpost."""
    y = points[:, 1]
    y += PANEL_ADVANCE * np.clip((y + .550) / .340, 0., 1.)


def pieces(blocks):
    """Keep separate normal islands of a casting together, including both end caps."""
    parent = list(range(len(blocks)))

    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i

    seen = {}
    for i, block in enumerate(blocks):
        for vertex in block.round(8):
            neighbour = seen.setdefault(tuple(vertex), i)
            if neighbour != i:
                parent[root(i)] = root(neighbour)
    groups = {}
    for i in range(len(blocks)):
        groups.setdefault(root(i), []).append(i)
    return groups.values()


def reshape(mesh, transform, *, by_piece=False):
    """Recalculate normals only for deformed sections. Keep hard splits on returns."""
    from surfaces import weighted_normals

    blocks = mesh.points
    groups = pieces(blocks) if by_piece and len(blocks) > 1 else ([i] for i in range(len(blocks)))
    starts = np.cumsum([0] + [len(block) for block in blocks])
    for group in groups:
        whole = np.concatenate([blocks[i] for i in group])
        transform(whole)
        start = 0
        for i in group:
            points = blocks[i]
            new = whole[start:start + len(points)]
            deformed = np.ptp(new - points, axis=0).max() > 1.e-8
            points[:] = new
            if deformed:
                mesh.normals[i] = weighted_normals(points, mesh.faces[i] - starts[i])
            start += len(points)


def lining(key, points):
    """Station the equipment in the tooling coordinates of its parent subassembly."""
    name = key.split('/')[2]
    x, y, z = points.mean(axis=0)
    if name == "Headliner":
        return
    elif .447 < abs(x) < .461 and abs(z + .504) < .012 and -.16 < y < .32:
        points[:, 1] += PANEL_ADVANCE
    elif name == "Carpet":
        if abs(x) > .25:  # the two outlet returns, main carpet is cut in station space
            points[:, 1] += PANEL_ADVANCE
    elif name in ("SillRiser", "Threshold", "Sills", "SillsMetal", "Welt", "YarnEnds"):
        course(points)
    elif name == "Console":
        points[:, 2] += np.interp(points[:, 1], [-.818, -.785, -.710, -.57],
                                  [-.034, -.004, -.004, .0188])
    elif name in ("FloodLeft", "FloodRight", "Speaker", "SpeakerFlange",
                  "SpeakerWasher", "AnchorBase", "BeltAnchor", "Dome") or (
                      abs(x) < .14 and z > .49):
        # The rear dome has its own seating face on the downslope.
        points[:, 2] += -.004 if name == 'Dome' else (-.034 if y < -.66 else .0188)
    elif name in ("KickWall", "ForwardLedge", "SillBead"):
        # The forward end follows the panel. Leave the door end on its jamb.
        points[:, 1] += PANEL_ADVANCE * np.clip((points[:, 1] - .310) / .246, 0., 1.)
    elif name == "FirewallTop":
        y = points[:, 1]
        y[:] = np.interp(y, [.643, .981, .991],
                         [.643 + PANEL_ADVANCE, station(3.375) - .012, station(3.375) - .002])
    elif name == "Firewall":
        points[:, 1] += np.interp(points[:, 2], [-.367, -.235],
                                  [PANEL_ADVANCE, station(3.375) - .982])
    elif name in ("FireLiner", "FoamEdge", "Channels"):
        points[:, 1] += station(3.375) - .982
    elif y > .305 and z < .27:
        points[:, 1] += PANEL_ADVANCE


def locate_furniture(assembly):
    """Preserve track pitch, both seat detents and reach to pedals and control columns."""
    from cabin_fit import fit_lining, fit_leaf, fit_post, floor_rise

    for key, mesh in assembly.meshes.items():
        if key.startswith(("Cabin/FrontSeats/", "Cabin/Extinguisher/")):
            def move(points, key=key):
                if key.endswith(("/Strap", "/StrapWarp")):
                    upper = np.clip((points[:, 2] - .265) / .30, 0., 1.)
                    points[:, 1] += PANEL_ADVANCE * (1 - upper)
                    points[:, 2] += .0188 * upper
                else:
                    points[:, 1] += PANEL_ADVANCE
                points[:, 2] += RISE
            reshape(mesh, move)
        elif key.startswith("Cabin/Lining/"):
            reshape(mesh, lambda p, key=key: fit_lining(key, p), by_piece=True)
        elif key.startswith("Airframe/Doors/"):
            reshape(mesh, lambda p, key=key: fit_leaf(key, p))
        elif key.startswith("Cabin/WindowReveals/Windscreen/"):
            reshape(mesh, lambda p, key=key: fit_post(key, p), by_piece=True)
        elif key.startswith("Cabin/Structure/"):
            if "FirewallStep" not in key:
                reshape(mesh, floor_rise)
        elif key.startswith("Cabin/RearBench/"):
            for block in mesh.points:
                block[:, 2] += RISE


def cheek(points):
    """Take up the depth of the blind return ahead of the mounting face."""
    x, y, z = points.T
    taper = np.clip((abs(x) - .350) / .095, 0., 1.) * np.clip((z - .14) / .07, 0., 1.)
    thickness = np.maximum(.002, .089 - .045 * np.clip((x - .42) / .06, 0., 1.) - .066 * taper)
    from panel_sheet import setback
    join = .614 + setback(x, z)
    y[:] = np.minimum(y, join + thickness) + PANEL_ADVANCE
    x *= 1 - .012 * taper
    z += RISE


def deck_run(x, y):
    """Draw the outer wings of the shelf back under the curved glazing."""
    depth = np.interp(x, [-.50, -.44, -.38, -.31, -.20, -.11, .13, .19,
                          .31, .38, .44, .50],
                      [.074, .030, .014, .022, .008, 0., 0., .007,
                       .007, .005, .022, .07])
    a = np.interp(abs(x), [.30, .44, .50], [.65, .622, .55])
    b = np.interp(abs(x), [.30, .44, .50], [.724, .662, .640])
    return y + PANEL_ADVANCE - depth * np.clip((y - a) / (b - a), 0., 1.)


def deck(points):
    """Pitch the shelf about the screws. Preserve the lamp and rack seating faces."""
    x, y, z = points.T
    z += RISE - .104 * np.maximum(y - .64, 0.)
    y[:] = deck_run(x, y)
    corner = np.clip((abs(x) - .395) / .104, 0., 1.)
    x *= 1 - .049 * corner * np.clip((y - .55) / .087, 0., 1.)
    z -= .004 * np.clip((-x - .205) / .075, 0., 1.) * np.clip((y - .730) / .068, 0., 1.)

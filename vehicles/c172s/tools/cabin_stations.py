"""Locate cabin subassemblies in the 172S factory station frame, metres."""

import numpy as np

from stations import FIREWALL_Y, INCH
from surfaces import Y


def station(inches):
    """Distance along the cabin axis, positive forward."""
    return FIREWALL_Y - inches * INCH


# Sheet Y in the tooling coordinates, before any trim is installed.
PANEL_ADVANCE = station(16.66) - .6064
COMPASS_SETBACK = .052


def locate_panel(assembly):
    """Carry the equipment, its local frames and articulated pivots together."""
    advance = PANEL_ADVANCE * Y
    for key, mesh in assembly.meshes.items():
        if not key.startswith(("Cabin/InstrumentPanel/", "Cabin/Controls/")):
            continue
        if "/GlareShield/Compass/" in key:
            for points in mesh.points:
                points += advance - COMPASS_SETBACK * Y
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
        points[:, 2] += np.interp(points[:, 1], [-.70, -.57], [-.034, .0188])
    elif name in ("FloodLeft", "FloodRight", "Speaker", "SpeakerFlange",
                  "SpeakerWasher", "AnchorBase", "BeltAnchor", "Dome") or (
                      abs(x) < .14 and z > .49):
        # The rear dome has its own seating face on the downslope.
        points[:, 2] += -.034 if y < -.66 else .0188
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
    for key, mesh in assembly.meshes.items():
        if key.startswith(("Cabin/FrontSeats/", "Cabin/Extinguisher/")):
            def move(points, key=key):
                if key.endswith(("/Strap", "/StrapWarp")):
                    upper = np.clip((points[:, 2] - .265) / .30, 0., 1.)
                    points[:, 1] += PANEL_ADVANCE * (1 - upper)
                    points[:, 2] += .0188 * upper
                else:
                    points[:, 1] += PANEL_ADVANCE
            reshape(mesh, move)
        elif key.startswith("Cabin/Lining/"):
            reshape(mesh, lambda p, key=key: lining(key, p), by_piece=True)


def cheek(points):
    """Take up the depth of the blind return ahead of the mounting face."""
    x, y, z = points.T
    taper = np.clip((abs(x) - .350) / .095, 0., 1.) * np.clip((z - .14) / .07, 0., 1.)
    thickness = np.maximum(.002, .089 - .045 * np.clip((x - .42) / .06, 0., 1.) - .066 * taper)
    from panel_sheet import setback
    join = .614 + setback(x, z)
    y[:] = np.minimum(y, join + thickness) + PANEL_ADVANCE


def deck_run(x, y):
    """Forward station of a deck sample. Take up length ahead of the screw course."""
    # The port slot used to overhang the foot after stationing the panel.
    # Keep each bail rigid. Blend its two ends back into the crowned shelf.
    depth = np.interp(x, [-.505, -.45, -.36, -.31, -.182, -.115, .11, .185,
                          .305, .38, .445, .505],
                      [.079, .049, .039, .074, .074, .070, .040, .041,
                       .041, .037, .050, .089])
    a = np.interp(x, [-.49, -.37, -.3, -.18, -.11, .115, .18, .33, .42, .49],
                  [.54, .62, .653, .653, .653, .65, .647, .648, .596, .54])
    b = np.interp(x, [-.49, -.37, -.3, -.18, -.11, .115, .18, .33, .42, .49],
                  [.65, .722, .775, .775, .757, .744, .717, .717, .678, .65])
    return y + PANEL_ADVANCE - depth * np.clip((y - a) / (b - a), 0., 1.)


def deck(points):
    """Draw the leather shoulders inward into the space left by the rounded screen."""
    x, y, z = points.T
    y[:] = deck_run(x, y)
    corner = np.clip((abs(x) - .402) / .102, 0., 1.)
    x *= 1 - .018 * corner * np.clip((y - .575) / .087, 0., 1.)

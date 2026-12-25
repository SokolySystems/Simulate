"""Separate the removable leaves from the fixed body without editing the interior layer."""

import numpy as np
from skin_mesh import grid, patch
from surfaces import X, Z


def returns(assembly, kind, rim, side, reshape):
    """Recess the fixed sill, scuff strip and the lip behind the closed panel."""
    trim = assembly.group("Airframe/Jambs", "cabin_exterior")
    n = side * X
    edge = rim - 0.006 * n
    inside = rim - (0.021 if kind == "baggage" else 0.027) * n
    flange = inside.copy()
    flange[:, 1:] += (rim[:, 1:].mean(0) - rim[:, 1:]) * (0.05 if kind == "baggage" else 0.021)
    grid(trim("Enamel"), [edge, inside], side < 0, True)
    grid(trim("DoorSeal"), [inside, flange], side < 0, True)
    if kind == "baggage":
        # The bay extends through the fuselage behind the rear seats.
        # Turn the reveal inboard to the floor, roof and aft bulkhead.
        # The opposite wall closes it even when no trim layer is composed.
        bay = trim("BayPaint", "BaggageBay")
        flange = reshape(flange)
        throat = flange.copy()
        throat[:, 0] = -.393
        far = throat.copy()
        far[:, 0] = .390
        grid(bay, [flange, throat], False, True)
        grid(bay, [throat, far], False, True)
        bay.cap(far[::-1])
        leaf = assembly.group("Airframe/Doors/Baggage", "cabin_exterior")
        lining = leaf("Enamel", "InnerPanel")
        back = rim - .013 * n
        back[:, 1:] += .046 * (rim[:, 1:].mean(0) - rim[:, 1:])
        lining.cap(back)
        grid(lining, [back, back + .010 * n], False, True)
        for z in (-0.103, -0.368):
            p = rim[np.argmin(np.linalg.norm(rim[:, 1:] - [-1.30, z], axis=1))].copy()
            p[2] = z
            p -= 0.002 * X
            leaf("Brushed", "HingePins").bar(p - .039 * Z, p + .039 * Z, .0029, 12)
            for i in (-1, 0, 1):
                q = p + .025 * i * Z
                leaf("Enamel", "Knuckles").bar(q - .012 * Z, q + .012 * Z, .0042, 16)


def oil_flange(assembly, rim, host):
    """Fixed countersunk flange and rolled hinge barrel visible in 0460."""
    part = assembly.group("Airframe/CowlHardware", "nose_cowling")
    foot = rim - .004 * Z
    aperture = foot.copy()
    aperture[:, :2] += (rim[:, :2].mean(0) - rim[:, :2]) * .069
    grid(part("Enamel", "OilFlange"), [foot, aperture, aperture - .003 * Z], True, True)
    # The hinge pin stays in the fixed flange when the cover opens.
    # The straight hinge edge is the last segment of the oil-door outline.
    p = (rim[0] + rim[-11]) * .5 - .007 * Z
    axis = rim[-11] - rim[0]
    axis /= np.linalg.norm(axis)
    # Offset toward the aft corner. The turned leaf lies under the deck.
    p -= .0027 * axis
    normal = np.cross(axis, Z)
    # 0460 sees the cream hinge return projecting past the rebate.
    # Keep the crown below the closed lid and the moving knuckles on it.
    p += .0068 * normal - .00045 * Z
    q = p - .0045 * normal - .003 * Z
    part("Enamel", "HingePlate").box(
        q, (.020, .103, .002), .00065, 3, (normal, axis, Z), bevel=.00055
    )
    part("Brushed", "OilPin").bar(p - .053 * axis, p + .053 * axis, .003, 12)
    for i in (-2, 0, 2):
        q = p + i * .020 * axis
        part("Enamel", "OilHinge").bar(q - .0095 * axis, q + .0095 * axis, .004, 12)
    lid = assembly.group("Airframe/Doors/Oil", "nose_cowling")
    # A fan from the mean rim height pierces the dished cover near the latch.
    # Re-sample the deck after shrinking the footprint of the backing sheet.
    def underside(x, y):
        return host.point((x, y), 1) - .0032 * Z

    xy = rim[:, :2]
    back = np.array([underside(*q) for q in xy + .067 * (xy.mean(0) - xy)])
    liner = lid("Shield", "InnerPanel")
    patch(liner, back, flip=True, fill=underside, pitch=.018)
    grid(liner, [back, back + .0018 * Z], False, True)
    for i in (-1, 1):
        q = p + i * .020 * axis
        lid("Shield", "Knuckles").bar(q - .0095 * axis, q + .0095 * axis, .004, 12)


def split(assembly):
    """Transfer the pressed door blanks and their heads to their final hosts.

    The side and baggage blanks share a projection target during fitting.
    Partition only these two local batches before writing the final prims.
    """
    for name in ("CabinStripe", "Rivets/Doors"):
        key = "Airframe/" + name
        # Antenna fitting can have published a temporary projection target.
        assembly.stage.RemovePrim("/C172/" + key)
        source = assembly.meshes.pop(key)
        material, role, _, _ = assembly.metadata.pop(key)
        points = np.vstack(source.points)
        faces = np.vstack(source.faces)
        normals = np.vstack(source.normals)
        x, y, _ = points[faces].mean(axis=1).T
        which = np.where(y < -1, 2, np.sign(x))
        for side, hand in ((-1, "Left"), (1, "Right"), (2, "Baggage")):
            selected = faces[which == side]
            if len(selected):
                ids, local = np.unique(selected, return_inverse=True)
                host = assembly.group("Airframe/Doors/" + hand, role)
                host(material, name).add(points[ids], local, normals[ids])

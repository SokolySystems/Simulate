"""Removable column pin and striped ignition guard for parked survey views."""

import numpy as np
from surfaces import X, Y, Z, catmull_rom


def guard(assembly):
    """Bend the pin from the pilot shaft to the two guard rivets in 0394 and 0410."""
    path = "Cabin/ControlLock"
    part = assembly.group(path)
    # These are survey coordinates, already measured across the sloping
    # switch bank. The straight end passes through the shaft at its lock hole.
    # The exposed diagonal passes forward of the lead, then returns aft
    # to the saddle. A planar bend intersects the turns in the locked pose.
    # 0394 shows the free end below the column. The crook turns over
    # the exposed top of the column to the left of its mouth in 0393.
    pin = [(-240, 636, 203), (-232, 621, 236.8), (-233, 625, 254),
           (-244, 626, 253), (-249, 626, 240), (-247, 625, 220),
           (-264, 631, 196), (-289, 623, 157), (-302, 619, 144),
           (-337, 624, 144), (-372, 631, 140)]
    part("LockRod").sweep(.001 * catmull_rom(pin, samples_per_seg=4), .00245, Y, 12)
    # Printed sheet reconstructed in its own orthogonal frame. The upper
    # and lower stripe ends constrain both the width and the rake. Datum
    # at the inner fastener, in survey mm, with the pin behind the guard.
    origin = np.array([-355.549, 623.851, 142.900])
    right = np.array([.972831, -.231192, -.012299])
    up = np.array([.058548, .194276, .979198])
    normal = np.cross(up, right)

    def face(x, z, d=0.):
        return .001 * (origin + x * right + z * up + d * normal)

    def sheet(material, rim, offset, depth):
        part(material).loft([np.array([face(x, z, d) for x, z in rim])
                             for d in (offset, offset + depth)])

    sheet("PaintedIvory", [
        (-94.32, .68), (-93.5, 2.5), (-91.69, 3.47), (11.1, 4.35),
        (13.39, 2.77), (29.44, -16.56), (30., -18.25), (29.63, -19.78),
        (4.4, -54.55), (1.49, -56.9), (-85.31, -60.34), (-88., -59.8),
        (-89.4, -58.12)], 0., 1.7)
    for rim in (
        [(-90., -22.34), (-71.18, 3.4), (-51.53, 3.7), (-71.49, -22.17)],
        [(-55.65, -21.73), (-37.19, 3.82), (-18.99, 3.98), (-37.58, -21.34)],
        [(-22.42, -20.91), (-4.84, 4.04), (10.41, 4.1), (-5.42, -20.52)],
        [(8.55, -20.19), (19., -4.68), (28.71, -15.73), (25.2, -19.92)],
    ):
        sheet("Red", rim, -.14, .16)
    for x, z in ((-12.75, -1.29), (0., 0.)):
        part("SatinNickel").revolve(face(x, z), -normal,
                                    [(-.004, .0016), (.0002, .0025), (.0008, .002)], 16)
    part("Alloy", "Saddle").box(face(-6.2, -.65, 2.6), (.020, .002, .007), .0006, 2,
                                axes=(right, normal, up))
    # Cap widths vary between lines. The exclamation point is spaced
    # separately, leaving the same gap as between adjacent words.
    rows = [
        ("CAUTION", -82.1, -27.92, 49., .026, 6.08),
        ("!", -30.86, -26.59, 3.53, .026, 6.1),
        ("CONTROL LOCK", -81.55, -36.49, 84.4, .032, 5.97),
        ("REMOVE BEFORE", -80.87, -44.43, 81.48, .031, 5.68),
        ("STARTING ENGINE", -80.44, -50.87, 86.55, .037, 5.52),
    ]
    for i, (line, x, z, width, slope, height) in enumerate(rows):
        key = path + "/Line" + str(i)
        assembly.meshes[key].add([
            face(x + u * width - v * .089, z + u * width * slope + v, -.24)
            for u, v in ((0, -height/2), (1, -height/2), (1, height/2), (0, height/2))
        ], [(0, 1, 2), (0, 2, 3)])
        assembly.metadata[key] = "PaintedIvory", "display_surface", (), line

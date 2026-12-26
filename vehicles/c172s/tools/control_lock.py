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
    pin = [(-222, 621, 251), (-232, 621, 236.8), (-246, 622, 221),
           (-264, 623, 196), (-289, 621, 157), (-297, 620, 147),
           (-307, 619, 144), (-337, 616, 141), (-372, 614, 139)]
    part("LockRod").sweep(.001 * catmull_rom(pin, samples_per_seg=5), .00245, Y, 12)
    # The carrier leans across the barrel. The decal has its own baseline.
    outline = [(-434, 139.6), (-345, 143.6), (-328, 127), (-327, 124),
               (-353, 89), (-356, 87.5), (-437, 86), (-439, 88), (-436, 138)]

    def sheet(material, rim, y, depth):
        part(material).loft([.001 * np.array([(x, d, z) for x, z in rim]) for d in (y, y + depth)])

    sheet("PaintedIvory", outline, 610, 1.7)
    for x, z in ((-435, 118.6), (-408, 119.7), (-379, 120.9)):
        sheet("Red", [(x, z), (x+18, z+21.6), (x+33, z+22.2), (x+15, z+.6)], 609.83, .18)
    sheet("Red", [(-350, 122), (-339, 135), (-329, 125.5), (-332, 122.6)], 609.83, .18)
    for x, z in ((-369, 138.5), (-357.5, 139.6)):
        p = .001 * np.array([x, 610, z])
        part("Alloy").revolve(p, -Y, [(-.004, .0016), (.0002, .0023), (.001, .0017)], 12)
    # Folded retaining tab contacts the back of the plate and wraps the rod.
    part("Alloy", "Saddle").box((-.363, .6123, .1386), (.019, .0015, .007), .0006, 2)
    rows = [
        ("CAUTION!", -430.5, 113.6, 46.9, .038),
        ("CONTROL LOCK", -430.63, 106.53, 75.6, .033),
        ("REMOVE BEFORE", -430.78, 99.65, 73.4, .025),
        ("STARTING ENGINE", -430.72, 94.10, 77.25, .021),
    ]
    for i, (line, x, z, width, slope) in enumerate(rows):
        key = path + "/Line" + str(i)
        c = np.array([x-.5, 609.76, z])
        assembly.meshes[key].add([
            .001 * (c + u * width * (X + slope * Z) + v * (Z - slope * X))
            for u, v in ((0, -2.6), (1, -2.6), (1, 2.6), (0, 2.6))
        ], [(0, 1, 2), (0, 2, 3)])
        assembly.metadata[key] = "PaintedIvory", "display_surface", (), line

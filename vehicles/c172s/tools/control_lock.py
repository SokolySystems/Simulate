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
    pin = [(-222, 621, 251), (-232, 621, 236.8), (-246, 626, 221),
           (-264, 631, 196), (-289, 623, 157), (-297, 620, 147),
           (-307, 619, 144), (-337, 624, 144), (-372, 631, 140)]
    part("LockRod").sweep(.001 * catmull_rom(pin, samples_per_seg=5), .00245, Y, 12)
    # The guard is pitched and toed in toward the ignition switch.
    # Pattern coordinates in mm, referenced to the inner rivet.
    origin = np.array([-355.4, 624.0, 141.3])
    right = np.array([1.071, -.227, -.019])
    up = np.array([.044, .242, 1.043])
    normal = np.cross(up, right)
    normal /= np.linalg.norm(normal)

    def face(x, z, d=0.):
        return .001 * (origin + (x+357.5)*right + (z-139.6)*up + d*normal)

    outline = [(-440, 142.75), (-346, 144.2), (-331, 127), (-330.8, 124),
               (-353, 89), (-356, 87.5), (-436, 84), (-438, 86), (-442, 140)]

    def sheet(material, rim, offset, depth):
        part(material).loft([np.array([face(x, z, d) for x, z in rim])
                             for d in (offset, offset + depth)])

    sheet("PaintedIvory", outline, 0, 1.7)
    for x, z in ((-439, 120), (-409, 120.6), (-379, 121.2)):
        sheet("Red", [(x, z), (x+18, z+21.9), (x+33, z+22.2), (x+15, z+.3)], -.17, .18)
    sheet("Red", [(-352, 122), (-340, 136), (-331, 125.3), (-333, 122.5)], -.17, .18)
    for x, z in ((-369, 138.35), (-357.5, 139.6)):
        part("Alloy").revolve(face(x, z), -normal,
                              [(-.004, .0016), (.0002, .0023), (.001, .0017)], 16)
    part("Alloy", "Saddle").box(face(-363.2, 139, 2.6), (.020, .002, .007), .0006, 2,
                                axes=(right / np.linalg.norm(right), normal, up / np.linalg.norm(up)))
    rows = [
        ("CAUTION!", -431.5, 114, 47., .032),
        ("CONTROL LOCK", -431.5, 106.6, 76.8, .024),
        ("REMOVE BEFORE", -431.2, 99.4, 74.5, .021),
        ("STARTING ENGINE", -431.1, 93.35, 78.1, .018),
    ]
    for i, (line, x, z, width, slope) in enumerate(rows):
        key = path + "/Line" + str(i)
        assembly.meshes[key].add([
            face(x + u * width - v * slope, z + u * width * slope + v, -.24)
            for u, v in ((0, -2.6), (1, -2.6), (1, 2.6), (0, 2.6))
        ], [(0, 1, 2), (0, 2, 3)])
        assembly.metadata[key] = "PaintedIvory", "display_surface", (), line

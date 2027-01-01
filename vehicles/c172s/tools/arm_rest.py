"""Forward audio sockets and the rolled pilot armrest, IPC 23-51-00 Fig 01.

Dimensions on the trim tool are in millimetres. The mounting strip is
visible in 0393 and 1834 on the pilot side only. The second pair seen
edge-on in 0398 sits directly on the starboard moulding.
"""

import numpy as np

from skin_mesh import patch
from surfaces import X, Y, Z, circle, rounded, unit


# One common slope for the plate, the straight land and both through axes.
PITCH = .133
SLOPE = unit(Y + PITCH*Z)
UP = np.cross(X, SLOPE)
PORT = np.array([-.46435, .3848, .15760])
STARBOARD = np.array([.478, .402, .1546])
RIGHT_RAKE = .212
# Relative to the panel on the temporary fixture. The outlet and the
# socket in the vacuum forming have to move together.
VENT = np.array([-.4827, .5318, .0709])
COURSES = [323, 326, 329, 333, 340, 352, 383, 416, 427, 450, 475, 517, 531, 564]


def ledge(x, y, cove):
    """Press a flat jack land into the return and ease its two corners.

    These are the tangent breaks in 1831. At the hinge end the pressing
    finishes sharply. Forward it feathers in under the air outlet.
    """
    s = [290, 323, 326, 329, 333, 340, 416, 450, 500, 531, 565, 595, 620, 688]
    nose = np.interp(y, s, [498, 497, 484, 462, 445, 443, 444, 445, 449, 455, 465, 481, 490, 480])
    high = np.interp(y, [300, 340, 420, 480, 531, 565, 595, 644, 766, 1045],
                     [152, 153, 162, 176, 187, 193, 195, 178, 135, 59])
    if 340 <= y <= 427:
        high = 1000*PORT[2] + PITCH*(y-1000*PORT[1])
    root = np.interp(y, s, [32, 31, 28, 26, 21, 21, 34, 41, 63, 88, 129, 160, 167, 154])
    root = min(high-16., max(root, cove+22))
    wall = x-3
    lip = min(nose, wall-1.4)
    r = min(1., (wall-lip)/32.)
    return [
        (wall, root), (wall-3*r, root+4.), (lip+4*r, root+12.),
        (lip+r, root+.75*(high-root)), (lip, high-5.2),
        (lip+.65*r, high-2.4), (lip+2.6*r, high-.56),
        (lip+5.2*r, high), (wall-6*r, high), (wall-2*r, high+.8),
        (wall, high+3.8)
    ]


def locations(side):
    """Matched axes for the recess, plate and jack bodies."""
    if side < 0:
        return PORT, .01514*SLOPE, UP
    return STARBOARD, .014*(Y+RIGHT_RAKE*Z), unit(Z-RIGHT_RAKE*Y)


def openings(side):
    """Bore the two ends of the pressed land, leaving a dark end below the sleeve."""
    centre, spacing, axis = locations(side)

    def cut(mesh, points, faces):
        cells = np.max(np.abs((points[faces]-centre) @ axis), axis=1) < 1.e-8
        land = np.unique(points[faces[cells]].reshape(-1,3),axis=0)
        if not len(land) or len(land) != cells.sum()+2:
            raise ValueError("the jack land must be one intact strip")
        outer,inner = [],[]
        for y in np.unique(land[:,1]):
            pair = land[land[:,1]==y]
            if len(pair)!=2:
                raise ValueError("each jack land course needs two edges")
            outer.append(pair[0])
            inner.append(pair[1])
        rim = np.vstack((inner, outer[::-1]))
        c,s = circle(20)
        d = .00494*(np.outer(c,X)+np.outer(s,unit(spacing)))
        holes = [centre+sign*spacing+d for sign in (-1,1)]
        patch(mesh,rim,holes)
        # The visible tool recess stops below the black light trap.
        # Cable and solder tabs are behind the trim in the service layer.
        for ring in holes:
            bottom = ring-.012*axis
            mesh.loft([ring,bottom], caps=False)
            mesh.cap(bottom)
        return faces[~cells]
    return cut


def faceplate(part):
    """Cut both pilot-side holes through a single satin-black strip."""
    sheet = part("BlackGloss", "AudioPlate")
    x, y = rounded(.0226, .0572, .0014, 3).T
    lower = PORT + np.outer(x, X) + np.outer(y, SLOPE)
    c, s = circle(20)
    rings = [(PORT + sign*.01514*SLOPE) + .00494*(np.outer(c, X)+np.outer(s, SLOPE))
             for sign in (-1, 1)]
    depth = .00079*UP
    patch(sheet, lower, rings, flip=True)
    patch(sheet, lower+depth, [opening+depth for opening in rings])
    sheet.loft([lower, lower+depth], caps=False)
    for ring in rings:
        sheet.loft([ring+depth, ring], caps=False)


def fitting(part, p, axis, microphone, seat):
    """Dark return behind the bore, radiused shoulder, washer and wrench flats."""
    # IPC items 2 and 3. The pilot-facing ends alone are needed in flight.
    # Nominal aircraft plug sizes, not dimensions for cutting new hardware.
    hole = .00264 if microphone else .00319
    sleeve = .00415 if microphone else .00442
    root = p + seat * axis
    part("SatinNickel", "JackWashers").revolve(root, axis, [
        (0., .00685), (.00037, .00710), (.00079, .00665),
        (.00079, .00504), (0., .00504)], 20, True)
    nut = part("SteelNut", "JackNuts")
    nut.revolve(root, axis, [(.00079, .00605), (.00115, .00691),
                (.00261, .00691), (.00321, .00592), (.00321, .00562),
                (.00079, .00562)], 6, True)
    # Two narrow crests above the locknut, then a rolled ferrule lip.
    part("Brushed", "MicrophoneBores" if microphone else "HeadsetBores").revolve(
        p, axis, [(-.0119, .00481), (seat+.00315, .00481),
                  (seat+.00345, sleeve), (seat+.00364, sleeve+.00017),
                  (seat+.00393, sleeve-.00011), (seat+.00418, sleeve+.00011),
                  (seat+.00468, sleeve), (seat+.00492, sleeve-.00042),
                  (seat+.00498, hole+.00033), (seat+.00467, hole),
                  (seat+.00396, hole), (-.0119, hole)], 18, True)
    part("HardRubber", "JackInsulators").revolve(p, axis, [
        (-.0119, hole-.00002), (seat+.0039, hole-.00002), (seat+.0039, hole-.00012),
        (-.0113, hole-.00012)], 18, True)
    part("HardRubber","JackStops").bar(p-.01199*axis,p-.01191*axis,hole,18)


def equipment(part):
    """S1102-1 forward and S1612-1 aft, in the order in detail A."""
    faceplate(part)
    for side in (-1, 1):
        centre, spacing, axis = locations(side)
        for sign in (-1, 1):
            fitting(part, centre+sign*spacing, axis, sign>0, .00079 if side<0 else 0.)

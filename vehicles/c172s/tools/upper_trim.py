"""Upper seat trim, overhead harness exits and loose rear belt fittings in 0399–0400."""

import numpy as np

from cabin_stations import FLOOR
from surfaces import X, Y, Z, rounded, unit
from windscreen_trim import bezier


def lap_joint(part, datum):
    """Park the buckle and its slide on each end of the same continuous web."""
    arch = bezier([(.165,-.861,-.218),(.144,-.857,-.207),
                   (.084,-.859,-.195),(.006,-.860,-.189)], 11)
    end = bezier([arch[-1],(-.065,-.862,-.190),(-.164,-.856,-.202),
                  (-.183,-.843,-.212)], 12)
    path = datum + np.vstack((arch, end[1:]))
    path += .008*Y
    part("LapWeb","Webbing").sweep(path, 1., Y, section=rounded(.044,.0012,.00045,2))
    for side, segment in ((1, path), (-1, path[::-1])):
        p = segment[0]
        u = unit(p-segment[3])
        v = unit(np.cross(u,Y))
        axes = (u, np.cross(v,u), v)
        part("Brushed","LapSlide").box(p-.020*u+.003*Z, (.022,.039,.005),
                                       .0018, 2, axes)
        # The web goes into the casing. Seat the release on its upper face.
        centre = p+.007*u+.005*Z
        case = (.059,.046,.028) if side < 0 else (.046,.046,.025)
        part("BlackGloss","LapTongue").box(centre, case, .010, 3, axes, .004)
        part("Retainer").box(centre-.49*side*case[2]*v, (.027,.029,.003), .001, 2, axes)


def slot_axis(x):
    """Slot centreline in plate coordinates, staggered for the crossing."""
    return -.022 + .0182*(abs(x)-.004)/.0607 + .0025*np.clip(x/.004, -1., 1.)


def plate(x, y, height):
    """World surface shared by the cover, webbing, slot returns and screw heads."""
    z = .7439 + .522*y + .0081*(x/.0647)**2 + height
    z -= .006*np.maximum(0.,-x/.0647)**2
    return np.stack((x-.0145, y-.4207, z),axis=-1)


def build(assembly):
    """Dress the bench above the cushion, leaving the seat and carriage geometry intact."""
    part = assembly.group("Cabin/RearBench")
    datum = (FLOOR+.536)*Z
    lap_joint(part, datum)

"""Upper seat trim, overhead harness exits and loose rear belt fittings in 0399–0400."""

import numpy as np

from cabin_stations import FLOOR
from seat_trim import AHEAD, UP, BACK_SEAMS, leather
from surfaces import X, Y, Z, rounded, unit
from windscreen_trim import bezier


def shoulder_welts(part, centre):
    """Sew the two long shoulder joins on each side of the centre bolster."""
    half = (.4125, .2525)
    weld = -.084

    def stitch(u, v, gauge):
        x, h, pad = leather(u, v, weld, half, False)
        edge = np.clip(1-(half[1]-v)/.054, 0., 1.)
        depth = .0695 - .051*(1-np.sqrt(1-edge*edge)) + pad
        path = centre - np.outer(x,X) + np.outer(h,UP) + np.outer(depth,AHEAD)
        part("Piping","ShoulderWelt").sweep(path,gauge,AHEAD,6)

    for side in (-1, 1):
        # Turn at the top of the pleats on the actual seat pattern.
        # Pick up its easing at both the weld and the shoulder radius.
        inner, _, outer = BACK_SEAMS
        for seam in (inner, outer):
            v = np.r_[weld+.0055,weld+.011,np.linspace(weld+.017,.192,14),.204,.211]
            stitch(np.full_like(v,side*(seam+(.0055 if seam == inner else -.0055))),v,.00085)
        u = np.linspace(inner+.0055,outer-.0055,19)
        stitch(side*u,np.full_like(u,weld+.0055),.00085)


def lap_joint(part, datum):
    """Park the buckle and its slide on each end of the same continuous web."""
    arch = bezier([(.164,-.861,-.218),(.148,-.862,-.201),
                   (.084,-.847,-.197),(.006,-.841,-.191)], 11)
    end = bezier([arch[-1],(-.065,-.843,-.190),(-.164,-.859,-.200),
                  (-.184,-.865,-.208)], 12)
    path = datum + np.vstack((arch, end[1:]))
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
    shoulder_welts(part, datum + [0.,-1.054,-.020])
    lap_joint(part, datum)

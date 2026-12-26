"""Upper seat trim, overhead harness exits and loose rear belt fittings in 0399–0400."""

import numpy as np

from cabin_stations import FLOOR
from seat_trim import AHEAD, UP, BACK_SEAMS, leather
from surfaces import Mesh, X, Y, Z, rounded, unit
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


def lap_joint(assembly, part, datum):
    """Span the central bolster with one length of web between the two lap fittings."""
    # Both tails on the cushion belong to the same web. Route the whole
    # named strap here so there is no second run buried inside the foam.
    key = "Cabin/RearBench/Webbing"
    assembly.meshes[key] = Mesh()
    arch = bezier([(.164,-.861,-.218),(.148,-.862,-.201),
                   (.084,-.847,-.197),(.006,-.841,-.191)], 11)
    end = bezier([arch[-1],(-.065,-.839,-.190),(-.166,-.846,-.209),
                  (-.189,-.847,-.240)], 12)
    path = np.vstack((arch, end[1:]))
    part("Webbing").sweep(path, 1., Y, section=rounded(.044,.0012,.00045,2))
    for side, index in ((1,0), (-1,-1)):
        p = datum + path[index]
        u = unit(side*X - .72*Z)
        v = np.cross(u,Y)
        part("Brushed","LapSlide").box(p-.026*u+.004*Z,(.022,.039,.004),
                                       .0018,2,(u,Y,v))
        part("BlackGloss","LapTongue").box(p+.014*Z, (.043,.048,.017),
                                           .008,3,(u,Y,v),.003)


def upper_harness(part):
    """Turn the stamped tongue over the doubled webbing at the rear shoulder loops."""
    for side in (-1,1):
        offset = .096 if side < 0 else 0.
        c = np.array([side*(.240+offset),-.889,FLOOR+.502])
        axis = unit(-side*.17*X-.35*Y+Z)
        across = unit(np.cross(Y,axis))
        normal = np.cross(axis,across)
        centre = c+.020*axis
        part("AnodizedBlack","TongueBar").bar(
            centre-.022*across,centre+.022*across,.0032,10)
        for sign in (-1,1):
            corner = centre+sign*.021*across
            part("AnodizedBlack","TongueBar").bar(corner,corner-.017*axis,.0026,8)
        # A short sewn loop runs from the slider back onto the shoulder web.
        line = bezier([centre+.003*normal,c+.037*axis+.004*Y,
                       c+.056*axis-.004*Y,c+.072*axis-.010*Y],8)
        part("Strap","BeltFold").sweep(line, 1., across, section=rounded(.036,.0012,.00045,2))
        for q in line[4:6]:
            a = q + .002*normal
            part("Piping","WebStitch/Weave").bar(a-.016*across,a+.016*across,.00055,6)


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
    lap_joint(assembly, part, datum)
    upper_harness(part)

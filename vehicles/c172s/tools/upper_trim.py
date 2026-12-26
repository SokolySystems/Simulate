"""Upper seat trim, overhead harness exits and loose rear belt fittings in 0399–0400."""

import numpy as np

from cabin_stations import FLOOR
from seat_trim import AHEAD, UP, BACK_SEAMS, leather
from surfaces import Mesh, X, Y, Z, rounded, unit
from windscreen_trim import bezier


def shoulder_welts(part, centre):
    """Sew the two long shoulder joins on each side of the centre bolster."""
    # Follow the seat cutter's own coordinate system and fan-out above
    # the horizontal weld. Stop where the cover turns over the foam.
    half = (.4125, .2525)
    for side in (-1, 1):
        for seam in BACK_SEAMS[::2]:
            v = np.linspace(-.042, .215, 17)
            u = np.full_like(v, side*(seam+.0055))
            u, v, pad = leather(u, v, -.084, half, False)
            edge = np.clip(1-(half[1]-v)/.054, 0., 1.)
            height = .0695 - .051*(1-np.sqrt(1-edge*edge))
            path = centre - np.outer(u, X) + np.outer(v, UP) + np.outer(height+pad, AHEAD)
            part("Piping", "ShoulderWelt").sweep(path, .0011, AHEAD, 6)


def lap_joint(assembly, part, datum):
    """Span the central bolster with one length of web between the two lap fittings."""
    # Both tails on the cushion belong to the same web. Route the whole
    # named strap here so there is no second run buried inside the foam.
    key = "Cabin/RearBench/Webbing"
    assembly.meshes[key] = Mesh()
    arch = bezier([(.159,-.868,-.230),(.140,-.868,-.207),
                   (.084,-.854,-.201),(.006,-.854,-.201)], 11)
    end = bezier([arch[-1],(-.065,-.854,-.201),(-.166,-.859,-.209),
                  (-.196,-.853,-.242)], 12)
    path = np.vstack((arch, end[1:]))
    part("Webbing").sweep(path, 1., Y, section=rounded(.044,.0036,.0014,2))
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
        part("Strap","BeltFold").sweep(line, 1., across, section=rounded(.036,.004,.0016,2))
        for q in line[4:6]:
            a = q + .002*normal
            part("Piping","WebStitch/Weave").bar(a-.016*across,a+.016*across,.00055,6)


def build(assembly):
    """Dress the bench above the cushion, leaving the seat and carriage geometry intact."""
    part = assembly.group("Cabin/RearBench")
    datum = (FLOOR+.536)*Z
    shoulder_welts(part, datum + [0.,-1.054,-.020])
    lap_joint(assembly, part, datum)
    upper_harness(part)

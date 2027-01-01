"""Fuel valve cover, engraved plate and removable pointer in 0395 and 1830.

The sloped plate is the reference plane. The aft and forward screws are
fixed. Only the ivory lever, its index, bearing and centre drive turn
together. The installed state is BOTH, as in the earlier cockpit set.
"""

import numpy as np

from cabin_stations import FLOOR, PANEL_FRAME
from surfaces import X, Y, Z, retaining_screw, rounded, unit

ORIGIN = np.array([-.0037, .5090, -.4602])
ALONG = Y*np.cos(np.radians(8.5)) + Z*np.sin(np.radians(8.5))
NORMAL = np.cross(X, ALONG)
AXES = (X, NORMAL, -ALONG)


def at(x, y, h=3.):
    """Plate chart in mm, positive forward and normal to the mounting."""
    return ORIGIN + .001*(x*X + y*ALONG + h*NORMAL)


PIVOT = at(-.96, 2.43, 0.)
LEVER = ("FuelPointer", "SelectorIndex", "ValveDrive", "ValveDriveCap", "SelectorPivot", "DriveSlot")


def base(part):
    """The plinth terminates just below the carpet, with a rounded top return."""
    u, v = rounded(.158, .143, .012, 6).T
    rim = ORIGIN + .007*X + np.outer(u, X) + np.outer(v, ALONG)
    bottom = rim.copy()
    bottom[:, 2] = FLOOR - PANEL_FRAME[2] - .001
    part("Crackle", "SelectorFoot").loft([bottom, rim-.0068*Z, ORIGIN+.99*(rim-ORIGIN)-.0029*Z,
                                          ORIGIN+.964*(rim-ORIGIN)])
    part("AnodizedBlack", "SelectorPlate").box(at(6.7, 0., 0.), (.143, .006, .105),
                                                .0128, 6, AXES, .00165)
    for x,y in ((-49.16,-42.3),(68.39,-42.3),(-27.1,-1.45),(23.58,-1.45)):
        retaining_screw(part, at(x,y), NORMAL, .00325, head="BluedSteel", seated=True)
    # Fine cuts near the aft edge of the plate and around the two middle screws.
    for x,y,dx,dy in ((-45.,-49.,1.98,-1.23),(-28.,-48.,7.21,.09),(-24.,-6.,-2.,1.74),
                      (25.,-8.6,-3.48,2.45),(14.,-36.,-4.28,-2.37),(23.9,-42.2,1.,-2.46),
                      (24.7,-51.4,-.38,2.),(19.,-40.,-.66,1.28),(-36.,-41.2,2.1,-2.6)):
        part("Alloy", "RubMarks").bar(at(x,y,3.08), at(x+dx,y+dy,3.08), .000123, 5, tip=.00004)


def diagram(part):
    """One mitred white stroke on an anodised plate, open towards the seats."""
    # Transfer of the two edges from 1830, completed under the pointer
    # using 0395. The side branches narrow towards their rounded ends.
    outside = [(-9.,-15.7),(-44.59,-9.5),(-45.0,-1.63),(-44.3,5.98),(-15.1,11.02),
               (-10.57,41.14),(-6.7,41.71),(-2.1,42.01),(2.52,41.78),(5.81,41.26),
               (11.12,11.02),(40.6,6.22),(41.35,-1.76),(40.61,-9.47),(6.94,-15.67)]
    inside = [(-9.9,-12.02),(-41.09,-6.54),(-41.49,-1.67),(-41.01,3.03),(-12.,7.91),
              (-7.39,37.98),(-5.14,38.23),(-2.1,38.41),(.62,38.24),(2.86,37.83),
              (8.04,7.83),(37.36,3.19),(37.84,-1.64),(37.48,-6.42),(7.61,-12.)]
    bands = [[at(*a, 3.15), at(*b, 3.15), at(*b, 2.99), at(*a, 2.99)]
             for a,b in zip(outside, inside, strict=True)]
    part("Ivory", "SelectorTrack").loft(bands)


def handle(part):
    """Rounded die casting with a rising upper edge and countersunk retaining screw."""
    lever = part("Ivory", "FuelPointer")
    def point(d, h, x=0.):
        return PIVOT + .001*(x*X + d*ALONG + h*NORMAL)
    part("BluedSteel", "SelectorPivot").revolve(
        PIVOT, NORMAL, [(.0034,.0101),(.0048,.0115),(.00745,.01148),(.009,.0105)], 26)
    lever.revolve(PIVOT, NORMAL, [(.0062,.0103),(.0079,.0118),(.0139,.01169),(.015,.01029)], 30)
    runs = [(-23.24,9.31,24.5,8.),(-22.62,10.92,25.14,9.),(-3.,19.77,22.95,10.77),
            (.0,20.12,22.6,10.74),(3.,19.67,22.34,10.),(42.91,6.48,17.74,7.7),
            (45.42,5.95,17.44,7.61),(46.17,5.29,16.99,7.23),(46.56,4.2,16.5,6.46)]
    sections = []
    for d,w,h,t in runs:
        x, y = rounded(w,t,.93,3).T
        sections.append(point(d,h-t/2) + .001*(np.outer(x,X) - np.outer(y,NORMAL)))
    lever.loft(sections)
    tip = np.array([point(39.25,18.39,-1.57),point(39.25,18.39,1.57),point(44.33,17.78)])
    part("HardRubber", "SelectorIndex").loft([tip-.00038*NORMAL,tip])
    part("Brushed", "ValveDrive").revolve(PIVOT, NORMAL,
        [(.0211,.00723),(.0233,.00724),(.02376,.00677),(.0238,.00626),(.0231,.00593),(.0211,.00593)],
        28, True)
    part("Tarnish", "ValveDriveCap").revolve(PIVOT, NORMAL,
        [(.02136,.00599),(.02348,.00595),(.02397,.00502),(.02432,.00328),(.02445,.00057)], 26)
    for axis in (X+.33*ALONG, ALONG-.33*X):
        a = point(0.,24.39)
        v = unit(axis)
        part("GuidePatina", "DriveSlot").box(a, (.00474,.00037,.00116), .0004, 2,
                                              (v,NORMAL,np.cross(v,NORMAL)))


def selector(assembly, part, fascia, *, left=False):
    """Install neutral fuel indication and six printed legends."""
    base(part)
    diagram(part)
    handle(part)
    if left:
        # A quarter turn in the tilted plate, before installation. Do
        # not rotate the lettering or fixed heads with the casting.
        turn = np.outer(ALONG,X) - np.outer(X,ALONG) + np.outer(NORMAL,NORMAL)
        for item in LEVER:
            mesh = assembly.meshes[fascia+"/Surround/"+item]
            for points, normals in zip(mesh.points, mesh.normals, strict=True):
                points[:] = (points-PIVOT) @ turn.T + PIVOT
                normals[:] = normals @ turn.T
    labels = (
        (-54.29,-1.63,13.87,23.65,"LEFT\n26.5 gal.\nLEVEL\nFLIGHT\nONLY"),
        (-2.29,47.53,15.49,9.82,"BOTH\n53.0 gal."),
        (49.86,-1.69,13.93,23.65,"RIGHT\n26.5 gal.\nLEVEL\nFLIGHT\nONLY"),
        (20.53,47.84,17.52,9.33,"ALL FLIGHT\nATTITUDES"),
        (-22.94,47.84,14.52,9.33,"TAKEOFF\nLANDING"),
        (46.,30.26,18.91,9.96,"FUEL\nSELECTOR"),
    )
    for i,(x,y,w,h,words) in enumerate(labels):
        name = fascia + f"/Placards/Fuel{i}"
        assembly.display(name, np.zeros(3), .001*w, .001*h, words)
        mesh = assembly.meshes[name]
        points = mesh.points[0]
        points[:] = at(x,y,3.21) + np.outer(points[:,0],X) + np.outer(points[:,2],ALONG)
        mesh.normals[0][:] = NORMAL

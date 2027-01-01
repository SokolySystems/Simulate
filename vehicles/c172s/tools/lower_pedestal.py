"""Formed pedestal below the Skyhawk switch bank, in the panel tool frame.

All callouts and print boxes follow the installed N642SP photographs.
The lower warning card is one substrate. Atlas boundaries follow lines
of ink, independently of the geometry of the card.
"""

import numpy as np

from hand_mic import microphone
from label_type import CARD_WIDTH, CARD_PITCH, NOTICE
from surfaces import X, Y, Z, rounded, retaining_screw, unit


def print_at(assembly, fascia, name, words, width, height, face):
    """Place a stencil on a measured plane. Distances on the template are mm."""
    path = fascia + "/Placards/" + name
    assembly.display(path, np.zeros(3), width*.001, height*.001, words)
    if name in ("Jack", "Shutoff"):
        assembly.stencils[path] = fascia + "/Surround/Pedestal"
    mesh = assembly.meshes[path]
    points = mesh.points[0]
    points[:] = [face(1000*x, 1000*z) for x, _, z in points]
    mesh.normals[0][:] = unit(np.cross(points[1]-points[0], points[3]-points[0]))


def ignition(assembly, part, fascia):
    """The torn left margin and curled adhesive face in 0068, 0407 and 0411–13."""
    def face(x, z, lift=0.):
        z -= .008*x
        return .001*np.array([x, 589.49 + .182*(z+160.5) + .009*x - lift, z])

    def points(corners, lift=0.):
        return np.array([face(x, z, lift) for x, z in corners])

    lines = (
        (-31.1, "THIS AIRCRAFT IS EQUIPPED WITH AN"),
        (-31., "ELECTRONIC IGNITION SYSTEM THAT"),
        (-30.9, "REQUIRES CONTINUOUS ELECTRICAL POWER."),
        (-28.1, "O NOT OPERATE AIRCRAFT WITH"),
        (-25., "W BATTERY VOLTAGE OR AN"),
        (-22.2, "PERATIVE CHARGING SYSTEM."),
    )
    for i, (left, words) in enumerate(lines):
        x, z = (38.3 + left)/2, -152.45 - 3.225*i
        print_at(assembly, fascia, "Ignition"+(str(i) if i else ""), words,
                 39.5-left, 3.08, lambda u,v: face(x+u, z+v, .19))

    edge = points(((-34.56,-149.72), (-34.56,-156.7), (-23.1,-171.75),
                   (-22.1,-172.21), (39.45,-172.21), (40.96,-171.63), (41.42,-170.08),
                   (41.42,-149.07), (40.95,-148.29), (39.4,-147.99), (-32.75,-147.99),
                   (-33.91,-148.42)))
    part("PlateFilm", "IgnitionPlate").loft([edge+.004*Y, edge])
    border = points(((-32.18,-159.6), (-32.18,-150.12), (39.46,-150.12),
                     (39.46,-171.3), (-22.91,-171.3)), .27)
    part("Ivory", "PlateRules").sweep(border, .000151, Y, 5)
    # The underside is a shallow curl with a darker adhesive strip down
    # its exposed edge. It crosses the first letters on the last rows.
    a, b = face(-34.9,-156.6,.37), face(-23.34,-171.48,.37)
    return_edge = face(-22.17,-166.47,1.67)
    curl = np.array([a,b,return_edge,face(-23.34,-163.93,2.19),face(-28.5,-159.23,1.77)])
    part("Sleeve", "Adhesive").loft([curl+.00022*Y, curl])
    part("Thread", "Fold").sweep([a, (a+b)/2-.00022*Y, b], .00019, Y, 6)
    for ends in (((6.,-148.3),(17.2,-159.6)), ((20.2,-148.2),(38.8,-166.8)),
                 ((28.,-148.8),(41.3,-161.7)), ((40.8,-151.),(41.6,-153.1)),
                 ((-22.6,-169.93),(-17.8,-172.2)), ((34.5,-171.1),(40.6,-172.2))):
        p, q = points(ends, .286)
        part("RubbedFilm", "LabelWear").bar(p, q, .000133, 5, tip=.000035)


def card(assembly, part, fascia):
    """The slightly canted 0505087-23 plate follows the slope above the ashtray."""
    def face(x, v, lift=0.):
        z = -296.14 + v + .013*x
        return .001*np.array([23.28 + x - .021*v, 529.34 - .126*z - lift, z])

    perimeter = np.array([face(x,v) for x,v in (
        (-52.66,-.38),(-52.66,-79.42),(-52.25,-79.91),(52.42,-79.91),
        (52.62,-79.25),(52.62,-.4),(51.62,0.),(-51.6,0.))])
    part("PlateFilm", "CategoryCard").loft([perimeter + .0035*Y, perimeter])
    offset = 1.96
    for name, rows in NOTICE.items():
        height = CARD_PITCH*len(rows)
        text = "\n".join(" ".join(words for _, _, words in row) for row in rows)
        at = -offset - height/2
        print_at(assembly, fascia, name, text, CARD_WIDTH, height,
                 lambda x,z: face(x, at+z, .18))
        offset += height
    # Upturned lip at the top with two short rubs on the return.
    lip = [face(x,z,d) for x,z,d in ((-52.6,-.61,.52),(-43.,-.22,.38),(-23.,-.11,.24),
                                    (14.,-.12,.19),(37.,-.24,.23),(45.,-.38,.39),(52.6,-.66,.7))]
    part("RubbedFilm", "LabelWear").sweep(lip, .000183, Y, 6)
    for x, z, reach in ((-52.3, -.11, 5.6), (-51.4, -.58, 3.8), (45.2, .22, 2.4),
                        (-50.9, -79.8, 4.0), (-17., -79.9, 1.6)):
        part("Alloy", "RubMarks").bar(face(x,z,.24), face(x+reach,z-.11,.39), .00026, 6, tip=.00011)


def tray(part):
    """Rolled ash receiver, separate lip and paired bright fasteners in 1828 and 1830."""
    # Side cheeks sit on the lower face, with a proud, slightly tipped door.
    axes = X, unit(Y+.067*Z), unit(Z-.067*Y)
    origin = np.array([-.02162, .57704, -.39858])
    def at(d, z):
        return origin + .001*(d*axes[1]+z*axes[2])

    part("Crackle", "TrayBezel").box(at(1.66,1.83), (.0831,.0084,.0417), .0075, 5, axes, .0021)
    part("HardRubber", "TrayReveal").box(at(-2.42,-2.1), (.0664,.0025,.039), .0034, 4, axes, .00085)
    door = part("TrayEnamel", "AshReceiver")
    door.box(at(-4.12,-2.41), (.064,.0044,.0367), .0023, 5, axes, .00168)
    door.box(at(-5.64,-19.68), (.0631,.0037,.0044), .002, 4, axes, .00122)
    for side in (-1, 1):
        retaining_screw(part, at(-2.34,0.) + side*.03754*X, -axes[1], .00335,
                        seated=True, head="ClipScrews")
    for x, z, length in ((-26., 22.26, 8.4), (-35.7, 21.7, 4.8), (7., 22.22, 4.51),
                         (-17.,-21.6,6.), (23.7,-21.7,2.54)):
        p = at(-.91 if z>0 else -6.4,z) + .001*x*X
        part("Alloy", "RubMarks").bar(p, p+.001*length*X, .00039, 6, tip=.0001)


def shutoff(assembly, part, fascia):
    """The red plunger has a brass neck and a turned insert inside a rolled rim."""
    base = np.array([.0357, .58186, -.40476])
    def turn(material, name, profile, facets):
        part(material, name).revolve(base, -Y, .001*np.array(profile), facets, seated=True)

    turn("Tarnish", "ShutoffSeat", [(-.8,7.8),(2.1,7.76),(2.9,7.25),(3.2,5.2)], 24)
    turn("ValveNut", "ShutoffNut", [(1.6,7.36),(3.7,7.33),(4.85,6.18)], 6)
    turn("Tarnish", "ShutoffStem", [(4.54,4.89),(9.86,4.89)], 18)
    turn("ShutoffRed", "FuelShutoff", [(8.28,4.7),(8.69,5.14),(20.36,5.14),
         (20.69,6.83),(21.49,10.92),(22.05,11.69),(22.97,12.17),(26.96,12.17),
         (27.95,11.74),(29.97,8.55),(30.65,8.02),(32.42,7.83),(32.86,7.48),
         (32.86,7.05),(32.38,6.85)], 36)
    turn("Brushed", "ShutoffCore", [(32.29,6.98),(32.6,6.89),(32.72,6.58),(32.78,.54)], 36)
    slope = 8.9 / 14.3

    def face(x,z):
        z = -444.85 + z/np.hypot(1.,slope)
        return .001*np.array([42.72+x, 579.94+slope*(z+438.), z])

    print_at(assembly, fascia, "Shutoff", "FUEL SHUTOFF\nPULL OFF", 34.6, 10.8, face)


def pedestal(assembly, part, fascia, view):
    """Fixed installations behind the lower switch bank."""
    microphone(assembly, part, fascia, view)
    ignition(assembly, part, fascia)
    print_at(assembly, fascia, "Jack", "MIKE\nJACK", 25., 9.,
             lambda x,z: .001*np.array([62.4+x,591.24+.112*z,-159.72+z-.025*x]))
    card(assembly, part, fascia)
    tray(part)
    shutoff(assembly, part, fascia)

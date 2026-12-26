"""Section 6 baggage stations. All dimensions are in cabin axes, in metres."""

import numpy as np
from cabin_stations import BAGGAGE_FLOOR, FLOOR, INCH, station, to_survey
from surfaces import X, Y, Z

REAR = station(108)
END = station(142)
FRONT = station(90) - .010
BOTTOM = BAGGAGE_FLOOR
LEDGE = FLOOR + .700
HALF = 14 * INCH
AFT = 10.75 * INCH
RISE = 10.25 * INCH


def side_width(z):
    """Turn from the 28-inch floor to the 33½-inch lower window line."""
    return np.interp(z, [BOTTOM, .065], [HALF, .42545])


def jamb(part, rim):
    """Turn the metal opening onto the port lining without a wall across the hatch."""
    throat = rim + .004 * X
    # The inboard edge of the lower reveal rolls up onto the raised carpet.
    # The thin hatch flange itself stays on the outer skin.
    inside = throat.copy()
    inside[:, 0] = np.maximum(-side_width(inside[:, 2]), throat[:, 0] + .012)
    inside[:, 2] = np.interp(inside[:, 2], [rim[:,2].min(), 0.], [BOTTOM+.012, 0.]) + np.maximum(inside[:,2], 0.)
    inset = inside - .005 * X
    inset[:, 1:] += .014 * (inside[:, 1:] - inside[:, 1:].mean(0))
    part("Carpet", "Jamb").loft([inset, inside, throat, throat + .035 * (inset - inside) - .001 * X], closed=True)
    part("WindowTaupe", "Binding").sweep(inside, .003, X, 8, closed=True)
    # Turn the upper binding under the lip of the jamb. The return
    # covers the seam above the hatch lining without moving the flange.
    head = inside[inside[:,2] > rim[:,2].max()-.004]
    part("Carpet", "Jamb").loft([
        [p+.001*Z, p-.006*X, p-.006*X-.012*Z, p-.010*Z] for p in head])
    edge = inside.copy()
    # Follow the four straight runs out to the edges of the well. Leave
    # the clear opening full size even on the sloping bottom return.
    y, z = edge[:, 1:].T
    cy = .5 * (y.min() + y.max())
    cz = .5 * (z.min() + z.max())
    u = (y - cy) / (.5 * np.ptp(y))
    v = (z - cz) / (.5 * np.ptp(z))
    r = np.maximum(abs(u), abs(v))
    y[:] = .5 * (REAR + FRONT + (FRONT - REAR) * u / r)
    z[:] = .5 * (BOTTOM + LEDGE + (LEDGE - BOTTOM) * v / r)
    edge[:, 0] = -side_width(edge[:, 2])
    # A second bend directly above the top edge of the hatch carries
    # the trim out to the clear width before the lower window line.
    inset, inside = to_survey([inset, inside])
    turn = .62*inside + .38*edge
    upper = (edge[:, 2] > .26) & (inside[:, 2] > .12)
    turn[upper, 0] = -side_width(turn[upper, 2])
    part("Carpet", "PortWall").loft(
        [inset, turn - .005 * X, edge - .005 * X, edge, turn, inside], closed=True)


def aft_box(part):
    """The low extension is accessible through the foot of the FS108 partition."""
    top = BOTTOM + RISE
    wall = part("Carpet", "Partition")
    wall.loft([[ (x, y, z) for x, z in ((-side_width(top), top),
                (side_width(top), top), (side_width(.065), .065),
                (side_width(LEDGE), LEDGE), (-side_width(LEDGE), LEDGE), (-side_width(.065), .065))]
               for y in (REAR, REAR - .010)])
    box = part("Carpet", "Extension")
    for side in (-1, 1):
        wall.loft([[(side*x, y, z) for x, z in ((AFT, BOTTOM), (HALF, BOTTOM),
                    (side_width(top), top+.001), (AFT, top+.001))[::side]] for y in (REAR, REAR - .010)])
        box.loft([[(side * (AFT + .003) + dx, y, BOTTOM + dz + offset) for dx, dz in
                   ((-.003, 0.), (.003, 0.), (.003, RISE), (-.003, RISE))]
                  for y, offset in ((REAR, 0.), (END, .118))])
    # The vertical cheeks follow the same ramp as the floor and roof.
    # Rise gently with the cone, with the end section at the published
    # clear height. The shallow floor is continuous across the partition.
    for z in (BOTTOM - .003, top + .003):
        box.brow([[(x, y, z + dz + offset) for x, dz in
                   ((-AFT-.001, -.003), (AFT+.001, -.003),
                    (AFT+.001, .003), (-AFT-.001, .003))]
                  for y, offset in ((REAR, 0.), (END, .118))], hard_sides=True)
    box.box((0, END - .0025, BOTTOM + .118 + RISE / 2),
            (2 * AFT + .012, .006, RISE))


def rings(part):
    """Six eyes. Assumed 30 mm outside diameter and 4 mm wire, no close survey."""
    eyes = part("Brushed", "TieDownEyes")
    t = np.arange(12) * np.pi / 6
    for side in (-1, 1):
        for y, height in ((FRONT-.015, BOTTOM), (station(107), BOTTOM), (station(107), LEDGE-.015)):
            center = np.array([side * .303, y, height])
            sign = 1 if height < 0 else -1
            eyes.box(center + sign * .002 * Z, (.038, .018, .004), .003, 1)
            path = center + .013 * np.outer(np.cos(t), X)
            path += sign * np.outer(.015 + .013 * np.sin(t), Z)
            eyes.sweep(path, .002, Y, 5, closed=True)


def build(assembly, rim):
    """Lined baggage space behind the bench, with a shelf under the rear glazing."""
    part = assembly.group("Cabin/Baggage")
    jamb(part, rim)
    # Fabric facing follows the hatch and stops short of its latch and hinge.
    # Width decreases rapidly below the lower stringer of the new tub.
    hatch = assembly.group("Airframe/Doors/Baggage/Cabin")
    facing = hatch("CardVinyl", "Facing")
    courses = []
    for z, front, rear in ((-.293, -.421, -.340), (-.266, -.443, -.370),
                           (-.244, -.457, -.396),
                           (-.18, -.468, -.417), (-.08, -.474, -.420),
                           (.06, -.477, -.422), (.226, -.481, -.424),
                           (.242, -.478, -.422)):
        courses.append([(x+d, y, z) for x,y,d in ((rear,-1.58,0.), (front,-1.214,0.),
                        (front,-1.214,.003), (rear,-1.58,.003))])
    facing.loft(courses[::-1])
    # Pair of horizontal pressed lands seen on the inside of the hatch in 0465.
    for height in (.034, .095):
        spans = []
        for u, h in ((0.,.003),(.014,.009),(.264,.009),(.278,.003)):
            y = -1.532+u
            x = np.interp(height, [-.08,.06,.226],[-.420,-.422,-.424])-.15*u-.006
            spans.append([(x+dx,y,height+dz) for dx,dz in
                          ((-.004,-h),(.003,-h),(.006,-.7*h),(.006,.7*h),(.003,h),(-.004,h))])
        facing.loft(np.array(spans)[:,::-1])
    carpet = part("Carpet")
    mid = (REAR + FRONT) / 2
    # The carpet wraps over a thin pan. Relieve the underside near FS108
    # without narrowing the published flat width at the walking surface.
    carpet.brow([[(x,y,BOTTOM+z) for x,z in ((-HALF-.002,0.), (HALF+.002,0.),
                  (HALF-.008,-depth), (-HALF+.008,-depth))]
                 for y,depth in ((REAR,.003), (mid,.006), (FRONT,.006))], hard_sides=True)
    wall = [(side_width(z) + dx, z) for dx, z in
            ((0., BOTTOM), (.004, BOTTOM), (.007, .065),
             (.007, LEDGE), (0., LEDGE), (0., .065))]
    carpet.brow([[(x, y, z) for x, z in wall[1:] + wall[:1]] for y in (FRONT, REAR)], hard_sides=True)
    carpet.box((0, FRONT + .0035, (LEDGE + BOTTOM) / 2),
               (2 * HALF + .012, .008, LEDGE - BOTTOM))
    # Terminate in a thin tongue under the forward lip of the parcel
    # deck at Y -1365. No second top face under the rear window.
    liner = part("Liner")
    rows = []
    for y, half, h in ((FRONT, .42545, .300), (-1.295, .42545, .300),
                       (-1.36, .414, .298), (-1.365, .413, .298),
                       (-1.367, .413, .291), (-1.373, .413, .290),
                       (REAR, .42545, .290)):
        rows.append([(u, y, z) for u, z in (
            (-half, h-.004), (.004-half, h), (half-.004, h), (half, h-.004),
            (half, .285), (-half, .285))])
    liner.loft(rows[::-1])
    # The rear lip holds the cargo eyes at the partition.
    liner.box((0, REAR + .009, LEDGE - .004), (2 * HALF, .018, .012), .004)
    aft_box(part)
    rings(part)
    restraints(part)


def restraints(part):
    """Secure the empty hold with the perimeter tapes on the six net eyes."""
    tapes = part("Webbing","CargoTapes")
    block = part("AnodizedBlack","BeltSockets")
    # Empty stowage. Keep the low tunnel accessible. The two returns
    # climb the bulkhead either side of the opening, IPC 25-20-20.
    for side in (-1, 1):
        x = side*.303
        path = [(x, FRONT-.015, BOTTOM+.018), (x, FRONT-.034, BOTTOM+.008),
                (x, FRONT-.091, BOTTOM+.002), (x, station(107)+.042, BOTTOM+.002),
                (x, station(107), BOTTOM+.018), (x, station(107), BOTTOM+.056),
                (x, station(107)+.013, .045), (x, station(107), LEDGE-.031)]
        tapes.sweep(path, .001, X, section=[(-10,-1),(10,-1),(10,1),(-10,1)])
        # The upper belt turns through a lined slot on the forward shelf lip.
        p = np.array([side*.338, FRONT-.013, .302])
        block.box(p,(.069,.029,.007),.003,1)
        tapes.sweep([p, p+.014*Y+.003*Z, p+.024*Y+.006*Z,
                     side*.338*X-1.155*Y+(FLOOR+.536+.174)*Z],
                    .001,X,section=[(-19,-1),(19,-1),(19,1),(-19,1)])
        for dx in (-.028,.028):
            q = p+dx*X
            part("Brushed","Fasteners").bar(q,q+.004*Z,.0032,8)
    for y in (FRONT-.091,station(107)+.042):
        tapes.sweep([(-.303,y,BOTTOM+.004),(.303,y,BOTTOM+.004)],
                    .001,Y,section=[(-8,-1),(8,-1),(8,1),(-8,1)])

"""Section 6 baggage stations. All dimensions are in cabin axes, in metres."""

import numpy as np
from cabin_stations import INCH, station
from surfaces import X, Y, Z

REAR = station(108)
END = station(142)
FRONT = station(90) - .010
BOTTOM = -.462
LEDGE = .125
HALF = 14 * INCH
AFT = 10.75 * INCH
RISE = 10.25 * INCH


def jamb(part, rim):
    """Turn the metal opening onto the port lining without a wall across the hatch."""
    throat = rim - .001 * X
    inside = throat.copy()
    inside[:, 0] = -HALF
    inset = inside - .005 * X
    inset[:, 1:] += .014 * (inside[:, 1:] - inside[:, 1:].mean(0))
    part("Carpet", "Jamb").loft([inset, inside, throat + .003 * X, throat], closed=True)
    part("WindowTaupe", "Binding").sweep(inside, .003, X, 8, closed=True)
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
    part("Carpet", "PortWall").loft([inset, edge - .005 * X, edge, inside], closed=True)


def aft_box(part):
    """The low extension is accessible through the foot of the FS108 partition."""
    top = BOTTOM + RISE
    wall = part("Carpet", "Partition")
    wall.box((0, REAR - .005, (top + LEDGE) / 2),
             (2 * HALF, .010, LEDGE - top))
    box = part("Carpet", "Extension")
    for side in (-1, 1):
        wall.box((side * (HALF + AFT) / 2, REAR - .005, BOTTOM + RISE / 2),
                 (HALF - AFT, .010, RISE))
        box.loft([[(side * (AFT + .003) + dx, y, BOTTOM + dz + offset) for dx, dz in
                   ((-.003, 0.), (.003, 0.), (.003, RISE), (-.003, RISE))]
                  for y, offset in ((REAR, 0.), (END, .118))])
    # The vertical cheeks follow the same ramp as the floor and roof.
    # Rise gently with the cone, with the end section at the published
    # clear height. The shallow floor is continuous across the partition.
    for z in (BOTTOM - .003, top + .003):
        box.loft([[(x, y, z + dz + offset) for x, dz in
                   ((-AFT, -.003), (AFT, -.003), (AFT, .003), (-AFT, .003))]
                  for y, offset in ((REAR, 0.), (END, .118))])
    box.box((0, END - .003, BOTTOM + .118 + RISE / 2),
            (2 * AFT + .012, .006, RISE))


def rings(part):
    """Six eyes. Assumed 30 mm outside diameter and 4 mm wire, no close survey."""
    eyes = part("Brushed", "TieDownEyes")
    t = np.arange(16) * np.pi / 8
    for side in (-1, 1):
        for fs, height in ((90, BOTTOM), (107, BOTTOM), (107, LEDGE - .015)):
            center = np.array([side * .303, station(fs), -.478 if fs == 90 else height])
            sign = 1 if height < 0 else -1
            eyes.box(center + sign * .002 * Z, (.038, .018, .004), .003)
            path = center + .013 * np.outer(np.cos(t), X)
            path += sign * np.outer(.015 + .013 * np.sin(t), Z)
            eyes.sweep(path, .002, Y, 6, closed=True)


def build(assembly, rim):
    """Lined baggage space behind the bench, with a shelf under the rear glazing."""
    part = assembly.group("Cabin/Baggage")
    jamb(part, rim)
    carpet = part("Carpet")
    mid = (REAR + FRONT) / 2
    length = FRONT - REAR
    carpet.box((0, mid, BOTTOM - .005), (2 * HALF + .012, length, .010))
    carpet.box((HALF + .004, mid, (LEDGE + BOTTOM) / 2),
               (.008, length, LEDGE - BOTTOM))
    carpet.box((0, FRONT + .004, (LEDGE + BOTTOM) / 2),
               (2 * HALF + .012, .008, LEDGE - BOTTOM))
    liner = part("Liner")
    liner.box((0, mid, LEDGE - .0075), (2 * HALF + .012, length, .015), .004)
    liner.box((0, REAR + .009, LEDGE + .006), (2 * HALF, .018, .012), .004)
    aft_box(part)
    rings(part)

"""Fixed upholstered returns between the quarter windows, belt line and rear deck."""

import numpy as np

from canopy import section
from surfaces import X, Z, unit
from cabin_stations import station


def quarters(part, path, side):
    """Turn the piping land onto the rail, rear post and baggage well."""
    p = path if side < 0 else path[::-1]
    normal = unit(np.cross(p, np.roll(p, -1, axis=0)).sum(0)) * -side
    # The bead sits 39 mm inboard. Use the far side of its rolled edge.
    axial = unit(np.roll(p, -1, axis=0) - np.roll(p, 1, axis=0))
    lip = p - .036*normal + side*.010*unit(np.cross(normal, axial))
    i = np.arange(len(p))
    # Clockwise in the port aperture, following the four tangent breaks.
    knots = [0, 7, 11, 14, 19, 23, 28, 32, 36, 38, 41, 44, 49, 54]
    y = np.interp(i, knots, [-1.373, -1.13, -.788, -.66, -.616, -.614, -.614,
                              -.632, -.845, -1.106, -1.206, -1.33, -1.37, -1.373])
    x = np.interp(y, [-1.375, -1.28, -1.1787, -1.019, -.83, -.728, -.613],
                  [.403, .426, .448, .475, .494, .497, .482])
    z = np.interp(i, knots, [.619, .633, .651, .657, .637, .484, .259,
                            .218, .218, .253, .279, .287, .315, .619])
    # Rear jamb at the junction with the rear glass.
    x += np.interp(i, [0, 4, 43, 48, 54], [-.012, 0., 0., .018, -.009])
    # The land stops on the pressed shoulder, then turns under the B
    # channel. At the rear step the carpet meets the cargo liner below
    # the aperture. The offsets are measured along the two opening rims.
    x += np.interp(i, [0, 1, 2, 4, 7, 8, 9, 10, 11, 14, 15, 17, 19,
                       28, 30, 39, 41, 42, 44, 45, 46, 47, 48, 49, 51, 53],
                   [0, -.002, 0, -.002, -.002, -.003, -.001, 0, 0,
                    0, -.002, 0, -.005, -.005, 0, 0, .001, 0, 0,
                    .005, 0, -.001, -.004, -.004, 0, 0])
    z += np.interp(i, [0, 1, 2, 8, 10, 11, 15, 18, 19, 31, 36, 37, 38, 39, 40,
                       41, 42, 44, 45, 47, 48, 49, 53],
                   [0, -.004, 0, 0, -.004, 0, 0, -.003, 0, .002, .003, -.002,
                    0, -.003, -.008, -.018, -.012, 0, .005, -.005, -.009, 0, 0])
    land = np.column_stack((side*x, y, z))
    # Turn around the break in slope of the lower rail between
    # neighbouring glazing points. The seal remains on the same chord.
    lip = np.insert(lip, 37, (lip[36] + lip[37]) * .5, axis=0)
    land = np.insert(land, 37, (land[36] + land[37]) * .5 - .0048*Z, axis=0)
    depth = side*.004*X
    part("Liner", "QuarterApron").loft(np.stack(
        (lip, land, land + depth, lip + depth)[::side], axis=1), closed=True)


def wrap_normals(p):
    """Turn from the roof onto each side of the compound rear glass."""
    mean = unit(np.cross(p, np.roll(p, -1, axis=0)).sum(0))
    # The forward hook is nearly vertical. A single backlight plane
    # pulls its seal out through the lower corner of the side panel.
    x, y, z = p.T
    amount = np.interp(abs(x), [.24, .34, .395, .43], [0., .39, .91, 1.])
    amount *= np.interp(z, [.49, .64, .69], [1., .72, .30])
    side = unit(np.column_stack((x, .25*(y + 1.38), .8*(z - .18))))
    return unit((1. - amount[:, None])*mean + amount[:, None]*side)


def parcel(part, path, side):
    """A pair of turned rear corners and a rising parcel shelf behind the bench."""
    p = path if side < 0 else path[::-1]
    lip = p - .036*wrap_normals(path)[::-side]
    # The window wraps around at the aft post. Its upper trim returns
    # up to the upholstered roof, and the centre seal meets its mirror.
    corner = lip[:32]
    i = np.arange(len(corner))
    x = np.interp(i, [0, 6, 9, 13, 14, 19, 26, 31], [0., .041, .307, .374, .396, .397, .410, .416])
    z = np.interp(i, [0, 6, 9, 14, 19, 26, 31], [.648, .647, .635, .616, .605, .418, .299])
    land = np.column_stack((side*x, np.interp(i, [0, 12, 13, 14, 16], [-1.363, -1.363, -1.353, -1.350, -1.363]), z))
    course = np.gradient((corner + land)*.5, axis=0)
    back = .004*unit(np.cross(course, land - corner))
    section(part("Liner", "RearPost"), np.stack(
        (corner, land, land + back, corner + back), axis=1))
    # Carry the shelf beyond the partition to the rolled lower seal.
    rim = lip[31:57].copy()
    rim[-1, 0] = 0.
    tread = rim.copy()
    tread[:, 1] = -1.365
    tread[:, 2] = .298
    edge = np.stack((tread, rim, rim - .007*Z, tread - .007*Z), axis=1)
    section(part("Liner", "RearDeck"), edge)


def centre_reveal(part, path):
    """Close the underside of the central rib between the two rear panes."""
    from baggage import BOTTOM, INCH
    p = path[np.r_[56:64, 0:2]]
    normals = wrap_normals(path)[np.r_[56:64, 0:2]]
    edge = p - .036*normals
    # POH 6-4, taken under the divider at FS105. Its unseen section
    # is a rounded channel, tapered into the shelf and headliner.
    top = np.array([-.018, -1.363, .657])
    edge = np.vstack((edge, top))
    y = np.sort(np.r_[edge[:, 1], station(105)])
    height = np.interp(y, edge[:, 1], edge[:, 2])
    inner = np.interp(y, [-1.75, -1.70, -1.63, station(105), -1.49, -1.42, -1.362],
                       [.482, .501, .53, BOTTOM + 34*INCH, .593, .634, .655])
    inner = np.minimum(inner, height - .006)
    profile = [(-.018, 1.), (-.016, .28), (-.012, .07), (-.007, 0.),
               (.007, 0.), (.012, .07), (.016, .28), (.018, 1.)]
    section(part("Liner", "RearDivider"), [[(x, j, a + r*(b - a)) for x, r in profile]
            for j, a, b in zip(y, inner, height, strict=True)])


def build(assembly, openings):
    """Consume the two continuous handed loops in their published winding."""
    part = assembly.group("Cabin/Frame")
    centre_reveal(part, openings["backLeft"])
    for side, name in ((-1, "Left"), (1, "Right")):
        quarters(part, openings["rear"+name], side)
        parcel(part, openings["back"+name], side)

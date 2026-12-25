"""Curved windscreen, sill and header, in the same metres as the 172S panel."""

import numpy as np
from panel import deck_fold, deck_surface
from surfaces import X, Y, Z, unit


def fair(knots, steps):
    """Interpolate open sections with shared first derivatives at each knot."""
    p = np.array(knots)
    tangent = np.gradient(p, axis=0)
    t = np.linspace(0, 1, steps, endpoint=False).reshape((1, steps) + (1,) * (p.ndim - 1))
    a = p[:-1, None]
    b = p[1:, None]
    slope = (1 - t) * tangent[:-1, None] - t * tangent[1:, None]
    values = a + t * t * (3 - 2 * t) * (b - a) + t * (1 - t) * slope
    return np.concatenate((values.reshape((-1,) + p.shape[1:]), p[-1:]))


def mirror(rows):
    """Return a continuous port-to-starboard curve from a centre-to-tip profile."""
    return np.concatenate((np.asarray(rows)[:0:-1] * [-1, 1, 1], rows))


def section(mesh, rings):
    """Join a sequence of convex sections in either direction of travel."""
    rings = np.asarray(rings)
    cross = np.cross(rings, np.roll(rings, -1, axis=1)).sum(axis=1)
    along = np.gradient(rings.mean(axis=1), axis=0)
    if np.sum(cross * along) < 0:
        rings = rings[:, ::-1]
    mesh.loft(rings)


def surround(part, path, up, normal, profile, closed=False):
    """Sweep a molded reveal. The section is in the local glass tangent frame."""
    width, height = np.asarray(profile).T
    rings = [p + np.outer(width, u) + np.outer(height, n) for p, u, n in zip(path, up, normal)]
    if closed:
        part.loft(rings, closed=True)
    else:
        section(part, rings)


def sill(inside, edge, up, normal):
    """Join the panel top and sidewalls to the windscreen in one contoured return."""
    lip = edge - .012 * normal + .001 * up
    # Wrap the padded nose into the well at the foot of the glass.
    # Only the upper seal follows the glazing. The ledge below it is
    # recessed, with the inboard edge hidden behind the folded deck.
    station = np.linspace(-8., 8., len(edge))
    x = np.sign(station) * np.interp(abs(station), np.arange(9),
        [0., .181, .329, .414, .451, .467, .477, .484, .492])
    y = np.minimum(deck_fold(x) - .004, edge[:, 1] - .018)
    z = deck_surface(y, x) - .001 + .001 * np.clip((x - .19) / .07, 0., 1.)
    z = np.minimum(z, np.interp(y, [.48, .55, .612, .65], [.136, .153, .178, .36]))
    # Pass outboard of the right sheet and the washer by the service
    # label. Leave the rubber contact on the supplied opening.
    x += np.interp(x, [.467, .473, .477, .481, .488, .492],
                   [0., .021, .044, .044, .019, .005])
    from cabin_stations import deck
    inner = np.column_stack([x, y, z])
    deck(inner)
    inner[:, 1] = np.minimum(inner[:, 1], edge[:, 1] - .018)
    middle = .52 * inner + .48 * lip + .002 * Z
    rings = [inner, middle, lip - .005 * Z - .006 * normal, lip - .003 * Z,
             lip, edge - .030 * Z - .006 * normal, middle - .013 * Z,
             inner - .012 * Z]
    # The two terminal sections fold aft under the post seal. Keep
    # the measured glass line itself unmodified.
    profile = np.stack(rings, axis=1)
    profile[[0, -1], :, 1] -= .020
    section(inside("Shroud"), profile)
    surround(
        inside("HardRubber"),
        edge,
        up,
        normal,
        [(-.012, -.017), (.001, -.016), (.005, -.012), (.005, -.002), (-.010, -.002)],
    )


def windscreen(inside, rims):
    """Keep the ledge and lower outlets in the panel frame."""
    edge = rims["sill"]
    up = unit(rims["sillTangent"] - edge)
    sill(inside, edge, up, unit(np.cross(up, np.gradient(edge, axis=0))))
    copilot_outlet(inside)
    outlet(inside, np.array([-.458, .535, .106]), X - .42 * Y + .06 * Z)


def copilot_outlet(part):
    """0393 and 0398 separate the angled silver valve from its fixed outer rim."""
    # Fix the seating lip independently of the tilting centre. The
    # upper arc lies 1.6 mm higher on the 0398 sight lines.
    rim = np.array([.48975, .53098, .07302])
    seat = unit(-X - .40035 * Y - .00292 * Z)
    part("DoorTrim").revolve(rim, seat, [
        (-.028, .035), (-.020, .038), (-.012, .0375), (-.006, .0351),
        (-.003, .0327), (-.001, .029), (-.001, .025), (-.028, .025),
    ], 40, True)
    part("AnodizedBlack").revolve(rim, seat, [
        (-.020, .028), (-.001, .0282), (.0006, .0278), (.001, .026),
        (.0003, .024), (-.002, .0225), (-.011, .021), (-.019, .021),
    ], 40, True)
    part("HardRubber").bar(rim - .022 * seat, rim - .017 * seat, .025, 40)
    throat = np.array([.48283, .51861, .07781])
    axis = unit(-X - 1.109 * Y + .519 * Z)
    part("Yoke").revolve(throat, axis, [
        (-.022, .0175), (-.017, .0205), (-.008, .0215), (-.003, .0206),
        (-.0004, .0198), (.0008, .0187), (.0008, .0178), (-.001, .0176),
        (-.021, .017),
    ], 40, True)
    part("Alloy").revolve(throat, axis, [
        (-.018, .018), (-.0005, .018), (0., .017), (-.001, .0165),
        (-.008, .0163), (-.012, .015), (-.014, .010), (-.0155, .004),
    ], 40)
    part("Retainer").revolve(throat, axis, [
        (-.016, .0046), (-.0145, .0046), (-.0138, .0038), (-.0136, .002),
    ], 24)


def outlet(part, center, facing):
    """Recessed directional eyeball air vent in a tapered molded surround."""
    axis = unit(facing)
    part("DoorTrim").revolve(center, axis, [
        (-.051, .0365), (-.028, .0395), (-.014, .038),
        (-.004, .0338), (0., .0302)], 28)
    # Turned satin-black retaining bezel with stepped inner groove.
    part("AnodizedBlack").revolve(
        center,
        axis,
        [
            (-0.002, 0.0295),
            (0.003, 0.0298),
            (0.0065, 0.0285),
            (0.0075, 0.0260),
            (0.0072, 0.0235),
            (0.0052, 0.0222),
            (0.0010, 0.0218),
            (-0.002, 0.0230),
        ],
        32,
        True,
    )
    # 0398 shows the silver dished valve in the lower outlet. The upper
    # one in 0404 has a projecting black sleeve and a smaller dark core.
    part("HardRubber").bar(center - .002 * axis, center + .001 * axis, .022, 32)
    part("Alloy").revolve(center, axis, [(.0005, .020), (.007, .0195), (.008, .018),
                                         (.004, .011), (.003, .005)], 36)
    part("Retainer").bar(center + .003 * axis, center + .009 * axis, .0045, 16)

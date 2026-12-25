"""Curved windscreen, sill and header, in the same metres as the 172S panel."""

import numpy as np
from headliner import roof_limit
from panel import deck_fold, deck_surface, glare_height
from surfaces import X, Y, Z, catmull_rom, retaining_screw, rounded, unit

# Measured anchors on c172.usdc with a fair curve through the wraparound
# corners. Each half runs from the centre plane to the A-pillar. Adjacent
# rows follow the sloping, compound-curved screen up to the wing root.
SECTIONS = np.array(
    [
        [
            (0, 0.914, 0.348),
            (0.181, 0.913, 0.342),
            (0.323, 0.904, 0.324),
            (0.411, 0.877, 0.301),
            (0.469, 0.826, 0.276),
            (0.502, 0.743, 0.239),
            (0.521, 0.635, 0.205),
            (0.530, 0.507, 0.182),
            (0.533, 0.410, 0.169),
        ],
        [
            (0, 0.835, 0.477),
            (0.176, 0.832, 0.475),
            (0.309, 0.819, 0.46),
            (0.404, 0.791, 0.44),
            (0.465, 0.743, 0.403),
            (0.503, 0.662, 0.367),
            (0.521, 0.556, 0.333),
            (0.529, 0.436, 0.302),
            (0.532, 0.352, 0.286),
        ],
        [
            (0, 0.705, 0.616),
            (0.168, 0.703, 0.612),
            (0.301, 0.690, 0.599),
            (0.392, 0.668, 0.576),
            (0.459, 0.632, 0.544),
            (0.498, 0.574, 0.503),
            (0.519, 0.494, 0.469),
            (0.528, 0.375, 0.443),
            (0.532, 0.289, 0.430),
        ],
        [
            (0, 0.555, 0.703),
            (0.168, 0.553, 0.701),
            (0.293, 0.547, 0.694),
            (0.384, 0.536, 0.661),
            (0.447, 0.520, 0.626),
            (0.490, 0.493, 0.598),
            (0.513, 0.439, 0.574),
            (0.525, 0.356, 0.553),
            (0.532, 0.283, 0.538),
        ],
        [
            (0, 0.427, 0.767),
            (0.158, 0.430, 0.765),
            (0.284, 0.442, 0.746),
            (0.374, 0.453, 0.704),
            (0.433, 0.455, 0.666),
            (0.473, 0.440, 0.645),
            (0.501, 0.417, 0.633),
            (0.521, 0.369, 0.621),
            (0.532, 0.327, 0.613),
        ],
    ]
)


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
    cross = np.cross(rings[0], np.roll(rings[0], -1, axis=0)).sum(axis=0)
    along = (rings[1] - rings[0]).mean(axis=0)
    if np.dot(cross, along) < 0:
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


def retaining_strip(outer, contact, edge, up, normal):
    """Fold the painted metal around the pane and bed the pane in a dark seal."""
    # Pin the outside fold to the exact original opening. Hide the return
    # beneath the adjacent sheet so no light comes through its old polygon.
    metal = [
        contact - 0.006 * normal - 0.002 * up,
        contact + 0.001 * normal - 0.002 * up,
        edge + 0.007 * normal + 0.003 * up,
        edge + 0.006 * normal + 0.009 * up,
        edge - 0.002 * normal + 0.009 * up,
        edge - 0.007 * normal - 0.005 * up,
    ]
    section(outer("WhitePaint"), np.stack(metal, axis=1))
    surround(
        outer("DoorSeal"),
        edge,
        up,
        normal,
        [
            (0.001, -0.004),
            (0.001, 0.004),
            (0.011, 0.004),
            (0.014, 0.0015),
            (0.014, -0.002),
            (0.010, -0.004),
        ],
    )


def panel_edge(y, x):
    """Upper or side contour of the smooth glare shield at the requested station."""
    return glare_height(y, x)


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
    z = deck_surface(y, x) - .001
    z = np.minimum(z, np.interp(y, [.48, .55, .612, .65], [.136, .153, .178, .36]))
    # Pass outboard of the right sheet and the washer by the service
    # label. Leave the rubber contact on the supplied opening.
    x += np.interp(x, [.467, .473, .477, .481, .488, .492],
                   [0., .021, .044, .044, .019, .005])
    from cabin_stations import deck_run
    y = np.minimum(deck_run(x, y), edge[:, 1] - .018)
    inner = np.column_stack([x, y, z])
    middle = .52 * inner + .48 * lip + .002 * Z
    rings = [inner, middle, lip - .005 * Z - .006 * normal, lip - .003 * Z,
             lip, edge - .019 * Z - .008 * normal, middle - .013 * Z,
             inner - .012 * Z]
    section(inside("Shroud"), np.stack(rings, axis=1))
    surround(
        inside("HardRubber"),
        edge,
        up,
        normal,
        [(-.012, -.017), (.001, -.016), (.005, -.012), (.005, -.005), (-.010, -.005)],
    )


def header(inside, edge, up, normal):
    """Recess the screen into the inner roof, wrapping under both wing roots."""
    # Meet the headliner at its last station. Return beneath the
    # retainer and overlap the pane by 5 mm along the glass tangent.
    x = edge[:, 0]
    land = np.column_stack([x, np.full_like(x, .199), roof_limit(x, .199) - .012])
    lip = edge - .007 * normal + .005 * up
    lip[:, 2] -= np.interp(abs(x), [.38, .45, .520], [0., .002, .005])
    middle = .5 * (land + lip)
    rings = [land, middle - .002 * Z, lip, lip + .004 * normal,
             edge - .005 * normal - .002 * up - .005 * Z, land + .006 * Z]
    section(inside("DoorTrim", "HeaderReturn"), np.stack(rings, axis=1))
    surround(inside("HardRubber", "HeaderSeal"), edge, up, normal,
             [(-.009, -.006), (.004, -.007), (.005, -.004), (.004, -.002), (-.010, -.002)])


def windscreen(inside, rims):
    """Take the glass tangent from the next measured row at each end."""
    for trim, edge, adjacent, direction in (
        (sill, "sill", "sillTangent", 1),
        (header, "header", "headerTangent", -1),
    ):
        rim = rims[edge]
        tangent = unit(rims[adjacent] - rim)
        normal = direction * unit(np.cross(tangent, np.gradient(rim, axis=0)))
        trim(inside, rim, tangent, normal)
    for key, side in (("postRight", 1), ("postLeft", -1)):
        post(inside, rims[key], side)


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
    if center[2] < .4:
        part("DoorTrim").revolve(center, axis, [
            (-.051, .0365), (-.028, .0395), (-.014, .038),
            (-.004, .0338), (0., .0302)], 28)
    else:
        # An oblique oval, turned over at its free edge. Its long axis
        # follows the root of the wing past the edge of the post cover.
        across = unit(np.cross(axis, Z))
        up = np.cross(axis, across)
        t = np.arange(48) * np.pi / 24
        if center[0] < 0:
            # The port post hides the forward flange up to the ball.
            centre = center + .071 * across + .034 * up
            width, height = .048, .051
            oval = np.outer(width * np.cos(t), across) + np.outer(height * np.sin(t), up)
        else:
            # The oval plane is inclined to the nozzle. Fit its two
            # diameters to the exposed arcs in 0399, 0403 and 0405.
            centre = center - .04096 * across + .01392 * up + .00817 * axis
            oval = (np.outer(np.cos(t), .07129 * across + .01145 * up - .05662 * axis)
                    + np.outer(np.sin(t), .05971 * up - .01672 * axis))
        rings = [centre + depth * axis + r * oval for depth, r in
                 ((-.014, .86), (-.008, .98), (-.005, 1.), (-.002, .995), (-.001, .955))]
        if center[0] > 0:
            # Draw the moulding down to the stationary rim, leaving
            # the spherical insert free to turn.
            seat = np.outer(np.cos(t), across) + np.outer(np.sin(t), up)
            rings.extend((centre - .0025 * axis + .945 * oval,
                          centre - .0025 * axis + .931 * oval,
                          centre - .001 * axis + .917 * oval))
            # The raised seat sweeps up behind the ball. The visible
            # fastener is above and outboard of the opening in 0403.
            outer = center - .007 * across - .005 * up + .036 * seat
            rings.append(outer - .003 * axis)
            part("Ivory").loft([outer - .0037 * axis, outer + .002 * axis,
                                center + .027 * seat + .001 * axis])
            retaining_screw(part, center - .013 * across - .039 * up + .002 * axis,
                            axis, .0033)
            for ring in rings:
                outboard = np.maximum(ring[:, 0] - .497, 0.)
                ring[:, 0] -= outboard - .031 * np.tanh(outboard / .031)
        else:
            for ring in rings:
                outboard = np.maximum(-ring[:, 0] - .498, 0.)
                ring[:, 0] += outboard - .028 * np.tanh(outboard / .028)
        section(part("DoorTrim", "VentFlanges"), rings)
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
    if center[2] < .4:
        part("Alloy").revolve(center, axis, [(.0005, .020), (.007, .0195), (.008, .018),
                                             (.004, .011), (.003, .005)], 36)
        part("Retainer").bar(center + .003 * axis, center + .009 * axis, .0045, 16)
    else:
        part("Yoke").revolve(center, axis, [(0, .021), (.011, .021), (.014, .023),
            (.020, .023), (.023, .020), (.024, .015), (.033, .014), (.033, .011),
            (.031, .010), (0, .010)], 28, True)
        part("Retainer").bar(center, center + .027 * axis, .011, 24)


def post(inside, edge, side):
    """One convex moulding from sill to wing root, with a rolled seam against the liner."""
    def relief(z):
        if side > 0:
            return np.zeros_like(z)
        return np.interp(z, [.34, .40, .445, .461, .48, .50, .52],
                         [0., .0055, .009, .0185, .012, .0006, 0.])

    # Continue the black seal behind the lower end of the cream lip.
    run = fair(edge, 4)
    depth = relief(run[:, 2])[:, None]
    rubber = [run - side * x * X - (y + t * depth) * Y for x, y, t in
              [(.005, -.001, 0), (.004, .004, 0), (.005, .009, 1),
               (.009, .008, 1), (.009, .003, 0)]]
    section(inside("HardRubber"), np.stack(rubber, axis=1))
    # Heights, lateral and longitudinal coordinates of the liner seam,
    # then the crown of the roll on the glass side. Millimetres. The
    # near-side lip in 0404 is hidden by the deployed visor in 0403.
    lower = [(151, 490, 260, 483, 344), (173, 485, 259, 477, 338),
             (192, 484, 256, 473, 331), (232, 484, 251, 469, 306),
             (350, 479, 196, 458, 267), (419, 477, 164, 454, 245),
             (461, 468, 141, 452, 231)]
    # The last three glass rows turn aft under the wing rather than
    # rising along the post. The cover returns to them along Y.
    rise_end = len(edge) - 3
    if side < 0:
        lower[-2:] = [(418, 459, 167, 454, 245), (461, 456, 147, 452, 231)]
        upper = [(488, 451, 113, 441, 218), (514, 423, 92, 425, 211),
                 (527, 423, 99.3, 416, 212.4), (544, 422, 109, 404, 208.3),
                 (566, 420, 121.3, 389, 206), (594, 419, 139.4, 378.4, 207.1),
                 (620.7, 418, 152.4, 373.9, 206.4), (637.7, 417, 162.2, 381, 197.3),
                 (647.6, 419, 170.5, 391.4, 191.4), (653.5, 437, 185.1, 409.9, 185.2),
                 (657, 446, 190.2, 426, 199.5)]
    else:
        lower = [(149, 483, 230, 477, 311), (169, 478, 229, 471, 307),
                 (191, 473, 225, 465, 299), (246, 469, 218, 457, 287),
                 (348, 461, 199, 450, 242), (425, 459, 179, 449, 232),
                 (454, 458, 166, 449, 228)]
        upper = [(490, 453, 112, 446, 225), (505, 440, 94, 440, 225),
                 (523, 431, 108, 425, 225), (553, 421, 116, 405, 223),
                 (586, 410, 131, 388, 224), (611, 403, 147, 380, 228),
                 (624, 398, 155, 374, 221), (632, 398, 159, 374, 217),
                 (644, 404, 166, 376, 213), (654, 415, 171, 379, 209)]
    loops, flange = [], []
    for z, x, y, a, b in fair(lower + upper, 3) * .001:
        # The outside return follows the measured glazing, extending
        # 5 mm under its retainer. The two visible rolls stay independent.
        upright = edge[:rise_end]
        rim_x, rim_y = [np.interp(z, upright[:, 2], c) for c in upright[:, :2].T]
        rim_y -= np.clip((z - .585) / .049, 0., 1.) * (upright[-1, 1] - edge[-1, 1])
        out = abs(rim_x) - .005
        front = rim_y - .005 - relief(z)
        # The mounting flange is recessed behind the rolled nose.
        # Run it along the glass instead of taking the straight chord
        # to the sill, which exposed a wide triangular cheek.
        r = min(.012, max(.001, (b - y) * .2))
        wrap = np.clip((.535 - z) / .070, 0., 1.)
        b = (1 - wrap)*b + wrap*(y + .076)
        # Blend the screw land into the header beneath the outlet.
        depth = np.clip((z - .460) / .086, 0., 1.)
        b += depth * min(.043, max(0., front - b - .009))
        bow = .009 * wrap
        profile = [(x + .009, y), (x, y + r), (.5*(a+x) - bow, .5*(b+y)),
                   (a, b - r), (a + .004, b), (a + .012, b + .004),
                   (out - .013, b + .005), (out, b - .003),
                   (out, y + .022), (x + .018, y + .004)]
        curve = catmull_rom(profile, samples_per_seg=3, closed=True)
        # A thin painted return behind the cream moulding reaches
        # the fixed rubber seal all the way from the header to the sill.
        start = min(front - .018, b - .012)
        flange.append([(side * u, v, min(z, roof_limit(u, v) - .001 - .35*(.660 - z)))
                       for u, v in ((out - .014, start), (out - .012, front - .004),
                                    (out - .006, front), (out, front), (out, start))])
        # Taper only the buried return under the falling outer roof.
        cap = np.array([roof_limit(u, v) for u, v in curve])
        top = upper[-1][0] * .001
        rise = np.clip((z - .550) / (top - .550), 0., 1.)
        height = z - rise * np.maximum(0., top - cap)
        loops.append(np.column_stack([side * curve[:, 0], curve[:, 1], height]))
    section(inside("DoorTrim", "PostCover"), loops)
    section(inside("WindowTaupe", "PostFlange"), flange)
    if side == 1:
        copilot_outlet(inside)
    else:
        outlet(inside, np.array([-.458, .535, .106]), X - .42 * Y + .06 * Z)
        retaining_screw(inside, [-.4120, .1685, .6221], .58 * X - .76 * Y + .28 * Z, .0038)
    nozzle = (.4295, .2877, .5743) if side > 0 else (-.4322, .2864, .5709)
    outlet(inside, np.array(nozzle), -.44 * side * X - Y - .57 * Z)

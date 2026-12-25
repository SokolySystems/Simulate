"""Curved windscreen, sill and header, in the same metres as the 172S panel."""

import numpy as np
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


def header(inside, edge, up, normal):
    """Recess the screen into the inner roof, wrapping under both wing roots."""
    # Meet the headliner at its last station. Return beneath the
    # retainer and overlap the pane by 5 mm along the glass tangent.
    x = edge[:, 0]
    reach = abs(x) - .71 * np.maximum(abs(x) - .444, 0.)
    y = np.interp(reach, [.36, .40, .42, .45], [.156, .166, .179, .189])
    z = np.interp(reach, [0., .060, .088, .120, .175, .320, .360, .380,
                           .400, .416, .425, .435, .442, .450, .460, .470],
                          [.748, .748, .743, .735, .727, .727, .726, .721,
                           .710, .698, .689, .679, .670, .660, .649, .642])
    z += np.interp(x, [-.49, -.46, -.445, -.43, -.412], [0., .004, .008, .004, 0.])
    land = np.column_stack([np.sign(x)*reach, y, z])
    lip = edge - .007 * normal + .005 * up
    lip[:, 2] -= np.interp(abs(x), [.38, .45, .520], [0., .002, .005])
    # The strip in 0404 is the aft lip of a channel. The structural
    # rail runs forward over the visor hinges to the straight retainer.
    heel = land + .31*(lip - land)
    heel[:, 2] = np.interp(abs(x), [0., .37, .43, .46, .54],
                           [.730, .732, .721, .703, .691])
    rings = [land, heel, lip, lip + .004 * normal,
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
    for tag, side in (("Right", 1), ("Left", -1)):
        post(inside, rims["post"+tag], side)
        notch(inside, rims["bead"+tag], rims["bend"+tag], side)


def notch(inside, bead, bend, side):
    """Follow the re-entrant edge around the leading edge, leaving the bend clear."""
    out = side * X
    along = unit(np.gradient(bead, axis=0))
    course = unit(np.cross(along, X))
    # At the notch the pane turns from the sidewall to the face of
    # the screen. The bend itself is uninterrupted transparent sheet.
    turn = np.argmin(np.linalg.norm(bead - bend[-1], axis=1))
    tilt = np.interp(np.arange(len(bead)), [0, turn-3, turn, len(bead)-1], [0., 0., .42, .87])
    normal = unit(out + tilt[:, None]*course)
    across = unit(course - tilt[:, None]*out)
    surround(inside("HardRubber"), bead, across, normal,
             [(-.004, -.006), (.002, -.009), (.005, -.006), (.004, -.002), (0, -.002)])
    # Wrap the end of the channel onto the outlet housing.
    land = np.column_stack((np.full(len(bead), side*.487),
                            np.linspace(.240, .265, len(bead)),
                            np.linspace(.642, .750, len(bead))))
    rim = bead - .005*normal
    web = .003*unit(np.cross(along, rim-land))
    section(inside("DoorTrim", "HeaderReturn"),
            np.stack((land, rim, rim + web, land + web), axis=1))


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
            centre = center + .032 * across + .011 * up
            width, height = .066, .052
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


def post(inside, glass, side):
    """One rolled cover from the sill to the wing channel, around the fixed seal."""
    run = fair(glass, 4)
    rubber = [run - side*x*X - y*Y for x, y in
              [(.002, -.001), (.002, .004), (.005, .009), (.009, .008), (.009, .003)]]
    section(inside("HardRubber"), np.stack(rubber, axis=1))
    # Millimetres. Height, seam, widthwise crest and distance from
    # the centreline. The top returns behind the vent to the visor rail.
    forms = [(239, 316, 500, 499), (276, 316, 480, 492), (310, 309, 476, 489),
             (363, 291, 472, 487), (460, 256, 466, 481), (526, 226, 462, 479),
             (565, 207, 458, 476), (593, 176, 451, 465), (610, 158, 442, 458),
             (623, 148, 432, 452), (639, 144, 419, 443), (657, 145, 406, 436),
             (674, 151, 391, 426), (693, 158, 379, 414), (711, 164, 373, 404),
             (726, 168, 376, 396), (735, 179, 391, 399)]
    if side < 0:
        forms.insert(10, (631, 145, 426, 448))
    loops, flange = [], []
    for z, y, a, x in .001*fair(forms, 3):
        gx, gy = [np.interp(z, glass[:, 2], c) for c in glass[:, :2].T]
        t = np.clip((z-.609)/.126, 0., 1.)
        out = abs(gx) - .008 - .084*t*t
        front = gy - .006 - .078*t*t
        b = front - .013
        r = np.clip((b-y)*.19, .003, .012)
        bow = .009 * (1 - t)
        profile = [(x + .009, y), (x, y + r), (.5*(a+x) - bow, .5*(b+y)),
                   (a, b - r), (a + .004, b), (a + .012, b + .004),
                   (out - .013, b + .005), (out, b - .003),
                   (out, y + .022), (x + .018, y + .004)]
        curve = catmull_rom(profile, samples_per_seg=3, closed=True)
        # Relieve the hidden side where the upper window bead rounds
        # the front corner. Flare down onto the sloping foot ledge.
        outer = np.clip((curve[:, 0]-.472)/.020, 0., 1.)
        land = np.interp(z, [.55, .592, .61, .632, .647], [0., .013, .026, .026, 0.])
        curve[:, 1] += land*outer*np.clip((b-curve[:, 1])/.038, 0., 1.)
        foot = np.clip((.279-z)/.040, 0., 1.)
        level = z + foot*np.interp(curve[:, 0], [.491, .510, .542], [-.010, .003, .009])
        loops.append(np.column_stack([side*curve[:, 0], curve[:, 1], level]))
        flange.append([(side*u, v, z) for u, v in (
            (out-.014, b-.012), (out-.012, front-.004), (out-.006, front),
            (out, front), (out, b-.012))])
    section(inside("DoorTrim", "PostCover"), loops)
    section(inside("WindowTaupe", "PostFlange"), flange)
    if side == 1:
        copilot_outlet(inside)
    else:
        outlet(inside, np.array([-.458, .535, .106]), X - .42 * Y + .06 * Z)
        retaining_screw(inside, [-.4120, .1685, .6221], .58 * X - .76 * Y + .28 * Z, .0038)
    nozzle = (.4295, .2877, .5743) if side > 0 else (-.4322, .2864, .5709)
    outlet(inside, np.array(nozzle), -.44 * side * X - Y - .57 * Z)

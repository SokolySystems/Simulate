"""Curved windscreen, sill and header, in the same metres as the 172S panel."""

import numpy as np
from panel import GLARE_STATIONS, glare_height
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
    lip = edge - 0.010 * normal + 0.002 * up
    # The broad return lies under the last 20 mm of panel top, then curves
    # diagonally round the coaming corners and continues to the door sills.
    control = mirror(
        [
            (0, 0.848, 0),
            (0.177, 0.847, 0),
            (0.314, 0.838, 0),
            (0.396, 0.811, 0),
            (0.436, 0.758, 0),
            (0.461, 0.695, 0),
            (0.481, 0.599, 0),
            (0.478, 0.508, 0.167),
            (0.48, 0.395, 0.141),
        ]
    )
    # Fix the height of each control before fairing. The shield ends
    # between stations. Keep the curve continuous beyond that edge.
    x, y, z = control.T
    control[:, 2] = np.where(y > GLARE_STATIONS[0][0], panel_edge(y, x) - 0.011, z)
    inner = fair(control, (len(edge) - 1) // (len(control) - 1))
    middle = 0.5 * (inner + lip) + 0.004 * Z
    rings = [
        inner,
        middle,
        lip - 0.005 * normal,
        lip,
        lip - 0.026 * Z + 0.006 * normal,
        edge - 0.042 * Z - 0.004 * normal,
        inner - 0.025 * Z + 0.004 * normal,
    ]
    section(inside("Shroud"), np.stack(rings, axis=1))
    surround(
        inside("HardRubber"),
        edge,
        up,
        normal,
        [(-0.017, -0.018), (0.002, -0.017), (0.009, -0.012), (0.010, -0.002), (-0.010, -0.001)],
    )
    # Return the ends of the brow into the door ledge. Keep the inboard edge
    # outboard of the panel markings. The side patches overlap the sill.
    side_knots = np.array(
        [
            (0.532, 0.155, 0.164),
            (0.543, 0.148, 0.173),
            (0.552, 0.143, 0.180),
            (0.560, 0.141, 0.182),
            (0.605, 0.132, 0.185),
            (0.646, 0.120, 0.180),
        ],
        dtype=float,
    )
    smooth_side = catmull_rom(side_knots, samples_per_seg=4)
    for side in (-1, 1):
        rings = []
        for y, low, high in smooth_side:
            h = high - low
            profile = [
                (0.501, low),
                (0.478, low),
                (0.4725, low + 0.0022),
                (0.4702, low + 0.0065),
                (0.4698, low + 0.50 * h),
                (0.4704, high - 0.0055),
                (0.4730, high - 0.0018),
                (0.4765, high),
                (0.493, high),
                (0.501, high - 0.004),
            ]
            # Leave the starboard end of the fascia and return screws clear.
            offset = .029 if side > 0 else 0.
            rings.append([(side * (x + offset), y, z) for x, z in profile])
        section(inside("Shroud"), rings)


def header(inside, edge, up, normal):
    """Recess the screen into the inner roof, wrapping under both wing roots."""
    target = fair(
        mirror(
            [
                (0, 0.334, 0.734),
                (0.144, 0.334, 0.731),
                (0.276, 0.334, 0.703),
                (0.355, 0.334, 0.661),
                (0.406, 0.330, 0.629),
                (0.438, 0.326, 0.615),
                (0.459, 0.313, 0.604),
                (0.473, 0.295, 0.601),
                (0.481, 0.278, 0.598),
            ]
        ),
        (len(edge) - 1) // 16,
    )
    lip = edge - 0.013 * normal - 0.009 * up
    rings = [
        target,
        0.5 * (target + lip) - 0.006 * Z,
        lip,
        lip + 0.011 * normal,
        edge - 0.002 * normal - 0.018 * up,
        target + 0.031 * Z,
    ]
    section(inside("DoorTrim"), np.stack(rings, axis=1))


def windscreen(inside, rims):
    """Seat the return on the glass boundary, with tangents from the fair surface."""
    grid = fair([fair(mirror(row), 4) for row in SECTIONS], 3)
    # Interpolate the corner shift towards the midline. Only tangent
    # directions use the interior of this grid. The skin owns the glass.
    delta = rims["sill"] - grid[0]
    grid += np.linspace(1., 0., len(grid))[:, None, None] * delta
    grid[-1] = rims["header"]
    grid[:, -1] = rims["post"]
    grid[:, 0] = rims["post"] * [-1, 1, 1]
    u, v = np.gradient(grid, axis=(0, 1))
    normal = unit(np.cross(u, v))
    sill(inside, grid[0], unit(u[0]), normal[0])
    header(inside, grid[-1], -unit(u[-1]), normal[-1])
    for side, i in ((-1, 0), (1, -1)):
        post(inside, grid[:, i], side)


def copilot_outlet(part):
    """0393 and 0398 separate the angled silver valve from its fixed outer rim."""
    rim = np.array([.48987, .53082, .07144])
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
        # Flat cream mounting disc visible in profile in 0399 and 0405.
        part("DoorTrim").revolve(center, axis, [
            (-.006, .051), (-.004, .054), (-.001, .054), (0., .052)
        ] if center[0] > 0 else [
            (-.008, .030), (-.001, .030), (0., .029)
        ], 40)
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
    """Carry the outer lip to the aperture while the vent and inner edge stay fixed."""
    # The post overlaps the door rail at one end and disappears under the
    # header at the other. Keep the interior edge clear of the forward scan.
    path = np.vstack(
        (
            [[side * 0.531, 0.480, 0.035], [side * 0.531, 0.495, 0.138]],
            edge,
            [[side * 0.519, 0.331, 0.641], [side * 0.504, 0.313, 0.672]],
        )
    )
    profile = catmull_rom(
        [
            (0, 0.002),
            (0.009, 0.003),
            (0.031, 0.004),
            (0.044, -0.002),
            (0.054, -0.012),
            (0.056, -0.029),
            (0.051, -0.059),
            (0.044, -0.071),
            (0.035, -0.077),
            (0.011, -0.076),
            (0, -0.068),
        ],
        samples_per_seg=2,
        closed=True,
    )
    toward = -side * X
    # Flare the single post shell in two directions as it rises to the
    # header. The exterior path and all retaining strips stay on the rim.
    loops = []
    for p in path:
        z = p[2]
        width = np.interp(z, [.035, .118, .28, .46, .55, .615, .672],
                          [.084, .078, .066, .067, .081, .112, .126])
        if side > 0:
            # From 0398 the foot of the post skims just the outer
            # crescent of the valve. It widens again under the sill.
            width = np.interp(z, [.035, .138, .28], [.053, .060, width])
        depth = np.interp(z, [.035, .138, .215, .35, .49, .58, .645, .672],
                          [.168, .180, .181, .146, .086, .086, .124, .136])
        loops.append(p + np.outer(profile[:, 0] * width / .056, toward)
                     + np.outer(profile[:, 1] * depth / .077, Y))
    section(inside("DoorTrim"), loops)
    if side == 1:
        copilot_outlet(inside)
    else:
        outlet(inside, np.array([-.458, .535, .106]), X - .42 * Y + .06 * Z)
    # The top of the post folds back under the header. The return overlaps
    # the outer crescent of the air outlet when viewed from across the cabin.
    shoulder = []
    for z, x in ((.505, .445), (.525, .425), (.545, .404), (.575, .383),
                 (.598, .372), (.608, .371), (.620, .375), (.640, .389),
                 (.652, .400), (.660, .413), (.663, .423)):
        a, b = rounded(.486 - x, .023, .010, 4).T
        shoulder.append(np.stack([side * (x + .486 + 2 * a) / 2, b + .1995,
                                  np.full_like(a, z)], axis=1))
    section(inside("DoorTrim"), shoulder)
    retaining_screw(inside, [side * .4249, .1875, .63978], -Y, .0038)
    nozzle = (.4295, .2877, .5743) if side > 0 else (-.4322, .2864, .5744)
    outlet(inside, np.array(nozzle), -.44 * side * X - Y - .57 * Z)
    for z in [0.353, 0.518]:
        p = np.array([side * 0.478, np.interp(z, edge[:, 2], edge[:, 1]) - 0.033, z])
        retaining_screw(inside, p, toward)

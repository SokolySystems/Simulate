"""Cabin sheets cut to the seven existing panes, sill, belly and tapered tail cone."""

import numpy as np
from skin_sections import floor_pan
from pxr import UsdGeom
from stations import FIREWALL_Y as FW
from surfaces import X, Y, Z, rounded, unit
from skin_doors import returns
from skin_mesh import chain, grid, joint, patch

AFT = -1.86
# Right side, from the keel to the cheek joint. The floor remains inside the sill radius.
KEEL = np.array(
    [
        (0, -0.561),
        (0.08, -0.560),
        (0.16, -0.559),
        (0.24, -0.557),
        (0.32, -0.554),
        (0.38, -0.550),
        (0.425, -0.544),
        (0.457, -0.537),
        (0.485, -0.526),
        (0.505, -0.508),
        (0.52, -0.483),
        (0.528, -0.451),
    ]
)
SIDE_Z = np.linspace(-0.535, 0.05, 13)
ROOF = np.array(
    [
        (0, 0.232),
        (0.065, 0.231),
        (0.13, 0.226),
        (0.192, 0.216),
        (0.25, 0.203),
        (0.30, 0.187),
        (0.346, 0.166),
        (0.382, 0.14),
        (0.409, 0.11),
    ]
)
REAR = np.array(
    [
        (-1.32, 0.436, 0.437),
        (-1.355, 0.397, 0.433),
        (-1.393, 0.34, 0.43),
        (-1.44, 0.266, 0.43),
        (-1.49, 0.186, 0.43),
        (-1.54, 0.134, 0.43),
        (-1.60, 0.118, 0.43),
        (-1.69, 0.115, 0.426),
        (-1.78, 0.112, 0.42),
        (AFT, 0.11, 0.409),
    ]
)
RAIL = np.array(
    [
        (0.294, 0.614, 0.535),
        (0.26, 0.61, 0.538),
        (0.18, 0.605, 0.539),
        (0.08, 0.60, 0.54),
        (-0.02, 0.595, 0.54),
        (-0.12, 0.59, 0.54),
        (-0.22, 0.585, 0.54),
        (-0.32, 0.58, 0.54),
        (-0.42, 0.575, 0.54),
        (-0.52, 0.57, 0.54),
        (-0.62, 0.56, 0.538),
        (-0.72, 0.55, 0.532),
        (-0.82, 0.538, 0.52),
        (-0.92, 0.525, 0.505),
        (-1.02, 0.51, 0.48),
        (-1.12, 0.488, 0.456),
        (-1.22, 0.463, 0.436),
        REAR[0],
    ]
)
FLOOR_Y = np.linspace(AFT, FW, 39)


def cheek(y, z):
    """Narrow the lower cheek toward the chin. Fit both side silhouettes, 0436 and 0457."""
    t = np.clip((y - 0.58) / (FW - 0.58), 0, 1)
    taper = np.interp(y, [FW, 1.45, 1.73, 1.93], [0.134, 0.241, 0.349, 0.385])
    return 1 - taper * t*t*(3 - 2*t) * np.clip(-z / 0.51, 0, 1)**1.32


def lower_profile(points):
    """Offsets from both lower silhouettes, sampled every 20 px in 0436 and 0457."""
    x, y, z = points.T
    # No offsets inside the induction frame or above the split. The dark fillet
    # aft of the nose bowl is a bend in the apron, not a second flange.
    stations = [0.47, 0.62, 0.76, 0.94, FW, 1.23, 1.38, 1.57, 1.72, 1.84, 1.93, 2.04]
    dx = np.interp(y, stations, [0, -11, -14, -25, -26, -16, -16, -8, 4, -11, -30, 0])
    dz = np.interp(y, stations, [0, -12, -13, -17, -12, -15, -10, 1, 10, 13, 7, 0])
    r = np.clip((np.abs(x) - 0.107) / 0.18, 0, 1)
    t = np.clip(-z / 0.48, 0, 1.15)
    scale = 0.001 * r**2 * (3 - 2 * r) * t**2.4
    scale *= np.clip((z + 0.627) / 0.103, 0, 1)
    q = points.copy()
    q[:, 0] += np.sign(x) * dx * scale
    q[:, 2] += dz * scale
    # The radius tightens under the split. The sheet just outside the
    # induction flange rolls up more sharply than the centre of the chin.
    corner = np.exp(-((y - 1.913) / 0.055)**2 - ((z + 0.191) / 0.069)**2)
    q[:, 0] -= 0.013 * np.sign(x) * corner * r
    q[:, 1] -= 0.009 * corner * r
    q[:, 2] += 0.005 * corner * r
    chin = np.exp(-((y - 1.708) / 0.101)**2 - ((z + 0.477) / 0.067)**2)
    q[:, 2] += 0.013 * chin * np.exp(-((np.abs(x) - 0.149) / 0.077)**2) * np.clip(r * 7, 0, 1)
    # The steepest part of the turn is outboard of the induction duct.
    side = np.exp(-((y - 1.842) / 0.065)**2 - ((z + 0.314) / 0.127)**2)
    q[:, 2] += 0.006 * side * np.clip(r * 3, 0, 1)
    q[:, 1] -= 0.0035 * side * np.clip(r * 3, 0, 1)
    roll = np.exp(-((y - 1.722) / 0.067)**2 - ((z + 0.477) / 0.071)**2)
    q[:, 2] += 0.008 * roll * np.clip(10 * r, 0, 1) * np.exp(-((np.abs(x) - 0.119) / 0.080)**2)
    radius = np.clip((-z - 0.34) / 0.17, 0, 1)
    q[:, 2] += radius * np.interp(y, [0.47, 0.59, 0.76, 1.06, 1.26, 1.47, 1.59, 1.65],
                                 [0, -0.011, -0.005, -0.003, -0.002, 0, 0.003, 0])
    # Opposite-side silhouettes constrain the lateral tuck independently
    # of the belly height. Keep the extension off the induction frame.
    fade = radius * r * np.clip((z + 0.65) / 0.089, 0, 1)
    ys = [0.47, 0.76, 0.94, FW, 1.23, 1.38, 1.57, 1.72]
    tuck = np.interp(y, ys, [0, 21, 30, 29, 26, 25, 17, 0])
    drop = np.interp(y, ys, [0, 8, 14, 13, 11, 7, 1, 0])
    q[:, 0] -= 0.001 * np.sign(x) * fade * tuck
    q[:, 2] -= 0.001 * fade * drop
    return contour_offsets(q)


def contour_offsets(q):
    """Fair the observed underside tangencies while keeping both sides symmetric.

    Each row is a longitudinal station, half breadth, height, fore-aft
    falloff and three displacement coefficients in mm. Both image rays
    constrain the same coefficients, even where they touch different ribs.
    """
    stations = np.array([
        [600, 425, -540, 150, -0.8, -2.5, -1.8],
        [790, 320, -538, 150, -11.4, -2.8, -0.9],
        [1020, 270, -542, 150, -4.5, -1.1, -2.8],
        [1263, 330, -524, 150, -1.8, -0.5, -3.4],
        [1460, 275, -500, 120, -4.8, -0.3, -4.1],
        [1590, 200, -485, 109, -3.5, -0.1, -0.3],
        [1689, 210, -464, 77, -2.5, 0.9, 0.3],
        [1774, 180, -383, 73, -10.1, 2.3, 1.8],
        [1840, 218, -309, 69, -12.6, 7.5, -0.2],
        [1895, 290, -235, 66, -6.3, 4.4, 1.8],
        [1928, 340, -140, 55, -2.4, 1.7, 3.2],
    ])
    x, y, z = (1000 * q).T
    dist = np.column_stack((y, abs(x), z))[:, None] - stations[:, :3]
    dist[:, :, 0] /= stations[:, 3]
    dist[:, :, 1:] /= [205, 117]
    weights = np.exp(-np.sum(dist**2, axis=2))
    delta = (weights @ stations[:, 4:]) * np.clip((abs(x) - 105) / 65, 0, 1)[:, None]
    # The lower lip of the induction frame limits the displacement inboard.
    chamfer = ((y - 1722) / 81)**2 + ((abs(x) - 119) / 61)**2 + ((z + 477) / 71)**2
    delta[:, 2] += 6.8 * np.exp(-chamfer) * np.clip((abs(x) - 105) / 13, 0, 1)
    delta[:, 2] += 8 * np.exp(-((y - 1720) / 90)**2) * np.clip((-z - 472) / 26, 0, 1) * np.clip(
        (185 - abs(x)) / 77, 0, 1
    )
    delta[:, 0] *= np.sign(x)
    fade = np.clip((y - 470) / 110, 0, 1) * np.clip((-z - 62) / 90, 0, 1)
    return q + 0.001 * delta * fade[:, None]


def aft_belly(points):
    """Fair the lower longeron under the luggage sill and the registration.

    The paired tangencies in 0446, 0449 and 0453 pick out the same turn
    of the sheet at different angles. Keep the registration band and
    upper baggage frame fixed. Move both sides of each seam together.
    """
    _, y, z = points.T
    stations = [0.81, 1.00, 1.27, 1.54, 1.80, 2.04, 2.33, 2.77, 3.14, 3.60, 4.15, 4.50, 4.81]
    cut = -np.interp(-y, [0.81, 1.27, 1.70, 1.86, 2.06, 3.70, 4.35, 4.81],
                     [0.426, 0.465, 0.463, 0.446, 0.358, 0.346, 0.319, 0.300])
    floor = -np.interp(-y, [0.81, 1.00, 1.31, 1.86, 4.808], [0.584, 0.587, 0.592, 0.597, 0.421])
    rise = np.interp(-y, stations, [0, 31, 66, 90, 106, 89, 79, 78, 79, 81, 87, 89, 86])
    p = points.copy()
    p[:, 2] += 0.001 * rise * np.clip((cut - z) / (cut - floor), 0, 1)
    # The luggage-side tangent in 0446 is closer to the vertical wall
    # than either of the long views in 0449 and 0453. Carry the full width
    # of the lower rail a little farther aft before rolling under it.
    weight = np.clip((-p[:, 2] - 0.263) / 0.183, 0, 1)
    stations = [1.89, 2.06, 2.33, 2.54, 2.86]
    gain = np.interp(-y, stations, [0, 0.053, 0.118, 0.053, 0])
    p[:, 0] *= 1 + weight * gain
    lift = np.interp(-y, stations, [0, 0.006, 0.010, 0.005, 0])
    p[:, 2] += weight * lift
    return p


def reshape(points):
    p = floor_pan(aft_belly(lower_profile(points)))
    # The upper and lower cowl laps now meet the actual stepped firewall.
    # Do not re-apply the offset formerly used to approximate that jog.
    return p


def fair_belly(assembly):
    """Move adjacent panels, seam returns and exhaust aperture together before seating hardware."""
    for key in (
        "Jambs/Enamel", "Jambs/DoorSeal", "Doors/Baggage/InnerPanel",
        "CabinWhite", "CabinStripe", "DoorRebates", "GearStruts", "TailCone", "NoseCowlingStripe",
        "NoseCowlingWhite", "CowlHardware/ServiceDoor", "CowlHardware/DoorSeal", "CowlHardware/Heat", "CowlHardware/HardRubber",
        "NoseBowl/WhitePaint", "NoseBowl/Baffle", "NoseBowl/HardRubber", "NoseBowl/Enamel",
    ):
        mesh = assembly.meshes["Airframe/" + key]
        for i, points in enumerate(mesh.points):
            if points[:, 2].min() >= .290:
                continue
            # Transform normals by the inverse transpose of the local deformation.
            steps = 0.0001 * np.eye(3)
            jac = np.stack([(reshape(points + d) - reshape(points - d)) / 0.0002
                            for d in steps], axis=1)
            mesh.normals[i] = unit(np.linalg.solve(jac, mesh.normals[i][:, :, None])[:, :, 0])
            mesh.points[i] = reshape(points)


def width(y, z):
    lower = np.interp(
        y, [AFT, -1.4, -1.22, -0.72, -0.5, 0.5, FW], [0.437, 0.478, 0.5, 0.53, 0.537, 0.539, 0.535]
    )
    upper = np.interp(
        y,
        [AFT, -1.5, -1.38, -1.22, -0.85, -0.65, -0.52, 0.5, FW],
        [0.407, 0.425, 0.436, 0.466, 0.52, 0.536, 0.539, 0.539, 0.533],
    )
    return (
        lower
        + (upper - lower) * np.clip((z + 0.48) / 0.55, 0, 1)
        - 0.009 * max(0, (-0.46 - z) / 0.087) ** 2
    ) * cheek(y, z)


def bottom(y):
    r = KEEL.copy()
    # The baggage sill aft of the wing drops below the forward door sill.
    sink = np.interp(y, [AFT, -1.31, -0.68, 0.53, FW], [0.084, 0.078, 0.046, 0.007, 0])
    r[:, 0] *= width(y, -0.451 - sink) / (0.528 * cheek(y, -0.451 - sink))
    r[:, 1] += np.interp(y, [AFT, -0.7, 0.6, FW], [-0.021, -0.018, -0.009, 0.012]) * (
        1 - (KEEL[:, 0] / 0.528)**4
    ) - sink * (KEEL[:, 0] / 0.528)**4
    r[:, 0] *= cheek(y, r[:, 1])
    return np.insert(r, 1, y, axis=1)


def firewall():
    return np.vstack((bottom(FW)[:-1], [(width(FW, z), FW, z) for z in np.linspace(-0.451, 0.002, 13)]))


def crown():
    t = np.linspace(0, np.pi / 2, 33)
    return np.stack((width(FW, 0.002) * np.sin(t) * (1 + 0.45 * np.cos(t)**2), t * 0 + FW, 0.002 + 0.328 * np.where(t == t[-1], 0, np.cos(t)) ** 0.53), 1)


def panes(stage):
    """Extract the authored boundary of each glazed disc, including intermediate fillets."""
    g = UsdGeom.Mesh.Get(stage, "/C172/Airframe/CabinGlass")
    p = np.asarray(g.GetPointsAttr().Get(), float)
    f = np.asarray(g.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
    edges = {(i, j) for face in f for i, j in zip(face, np.roll(face, -1))}
    rim = {i: j for i, j in sorted(edges) if (j, i) not in edges}
    result = {}
    while rim:
        i = min(rim)
        ring = []
        while i in rim:
            ring.append(p[i])
            i = rim.pop(i)
        a = np.array(ring)
        x, y, _ = a.mean(0)
        if a[:, 1].max() > 0.8:
            result["screen"] = a
        else:
            result[int(np.sign(x)), "door" if y > -0.6 else "rear" if y > -1.4 else "back"] = a
    return result


def outline(poly, side, shrink=0):
    """Offset a curved door perimeter inward by a constant margin."""
    pts = np.array(poly, float)
    tangent = unit(pts - np.roll(pts, 1, axis=0))
    inward = unit(tangent + np.roll(tangent, -1, axis=0))[:, ::-1] * [-1, 1]
    pts += inward * shrink
    return np.array([(side * width(y, z), y, z) for y, z in pts])


def baggage_opening():
    """Fit both jambs to 0446 and the aft reveal to 0466 before rolling the lower sill."""
    # Normalized distance from the front and top of a flat blank. The two
    # bows have opposite signs. The last 30 percent turns into the belly.
    blank = chain(rounded(0.430, 0.490, 0.040, 10), 0.042, True)
    aft = 0.5 - blank[:, 0] / 0.430
    down = 0.5 - blank[:, 1] / 0.490
    bow = down * (1 - down)
    crown = aft * (1 - aft)
    front = -1301.1 - 21.3 * down + 31.8 * bow
    rear = -1737.2 + 42.8 * down - 43.0 * bow
    top = 16.3 - 22.6 * aft + 7.3 * crown
    sill = -509.0 + 21.2 * aft - 26.9 * crown
    y = front + aft * (rear - front) - 103.5 * np.maximum(down - 0.7, 0) ** 2
    z = top + down * (sill - top)
    # The aft lip curves away from the upper doubler. Fade the measured
    # offsets out above the lock to preserve the lower corner in 0446.
    sweep = np.interp(
        z, [-290, -226, -170, -126, -72, -34, 0],
        [0, 0.75, 0.4, -0.38, -2.45, 1.5, 3.6],
    )
    y += sweep * np.clip((-y - 1630) / 72, 0, 1)
    return np.column_stack((y, z)) * 0.001


def doors(assembly, side, panes, panels, seals):
    # CCW in YZ, clipped corners alongside the inclined A post and lower longeron.
    opening = chain(
        [
            (0.495, -0.412),
            (0.470, -0.172),
            (0.424, 0.112),
            (0.407, 0.207),
            (0.387, 0.304),
            (0.377, 0.340),
            (0.362, 0.373),
            (0.337, 0.408),
            (0.286, 0.473),
            (0.231, 0.524),
            (0.178, 0.549),
            (0.135, 0.565),
            (-0.5, 0.514),
            (-0.574, 0.486),
            (-0.607, 0.462),
            (-0.612, 0.422),
            (-0.612, -0.409),
            (-0.606, -0.446),
            (-0.59, -0.471),
            (-0.561, -0.492),
            (-0.511, -0.501),
            (0.415, -0.501),
            (0.449, -0.496),
            (0.479, -0.481),
            (0.495, -0.454),
        ],
        0.05,
        True,
    )
    opening[:, 1] += 0.094 * np.clip((-opening[:, 1] - 0.12) / 0.38, 0, 1)
    # The vertical shut line passes just aft of the last latch fastener.
    opening[:, 0] += 0.064 * np.clip((-opening[:, 0] - 0.40) / 0.11, 0, 1)
    holes = [panes[side, "rear"]]
    for kind in ("door", "baggage"):
        if kind == "baggage":
            if side == 1:
                continue
            opening = baggage_opening()
        outer = outline(opening, side)
        inner = outline(opening, side, 0.0025 if kind == "door" else 0.0022)
        holes.append(outer)
        returns(assembly, kind, outer, side, reshape)
        joint(seals, outer, inner, side * X, 0.003)
        glass = [panes[side, "door"]] if kind == "door" else []
        patch(panels, inner, glass, (1, 2), side < 0, lambda y, z: (side * width(y, z), y, z))
    return holes


def cabin(assembly, glass):
    part = assembly.group("Airframe", "cabin_exterior")
    wall = part("WhitePaint", "CabinWhite")
    panels = part("WhitePaint", "CabinStripe")
    seals = part("DoorSeal", "DoorRebates")
    roof = part("WhitePaint", "CabinTrim")
    lower = part("Enamel", "GearStruts")
    apron = assembly.group("Airframe", "nose_cowling")("WhitePaint", "NoseCowlingWhite")
    for side in (-1, 1):
        sign = np.array([side, 1, 1])
        e = glass["screen"]
        # Ordered cut edges include both shared endpoints of every strip.
        from skin_sections import front_edges

        boundary = front_edges(e)
        sill = boundary["sill"][32::side]
        post = boundary["postLeft" if side < 0 else "postRight"]
        # Terminate the metal inside the gasket. The apron ends at the firewall cheek.
        rows = np.linspace(sill, crown() * sign, 8)
        grid(apron, rows, side < 0)
        floor = np.array([bottom(y)[-1] for y in FLOOR_Y]) * sign
        rail = np.vstack((RAIL[2:], REAR[1:]))[:, [2, 0, 1]] * sign
        rim = np.vstack(
            (
                floor,
                firewall()[-12:] * sign,
                rows[-2::-1, -1],
                post[1:],
                rail,
                [[side * width(AFT, z), AFT, z] for z in SIDE_Z[:0:-1]],
            )
        )
        holes = doors(assembly, side, glass, panels, seals)
        # A narrow formed shoulder behind the screen covers the inside post trim.
        shoulder = [(side * 0.540, y - 0.014, z) for _, y, z in post if z < .60]
        patch(
            wall, rim, holes, (1, 2), side < 0, lambda y, z: (side * width(y, z), y, z), 0.054, shoulder
        )
        grid(lower, [bottom(y) * sign for y in FLOOR_Y], side > 0)
        aft_roof(roof, side, glass, e, sign)


def roof_section(x, y, z, w):
    """Roll the crown onto the wing root at a shared metal or glass station."""
    peak = np.interp(
        y,
        [-1.32, -1.12, -.92, -.7, -.4, -.22, -.12, -.02, .08, .18, .26, .294],
        [.505, .610, .675, .724, .769, .784, .782, .771, .748, .717, .684, .670],
    )
    roll = np.clip((y + 0.04) / 0.24, 0, 1)
    shoulder = np.interp(y, [-1.32, -1.12, -1.02, -.82], [0, 4, 4, 0])
    arc = 0.35 * x**2 + 0.65 * np.abs(x)**(10 + shoulder)
    h = peak - (peak - z) * ((1 - roll) * arc + roll * (0.28 * x**2 + 0.72 * x**8))
    return np.stack((x * w, x * 0 + y, h), 1)


def roof_rows(x):
    """Sample the crown across the common glazing and sheet metal stations."""
    rows = [roof_section(x, *station) for station in RAIL[2:]]
    for row, peak in zip(rows, (.719, .753, .772, .779, .777, .770, .759, .746)):
        edge_height = row[-1, 2]
        turn = np.clip((np.abs(x) - .89) / .11, 0., 1.)
        arc = turn**2*(3 - 2*turn)
        row[:, 2] = peak + (edge_height - peak) * arc
    return rows


def aft_roof(mesh, side, glass, screen, sign):
    from skin_sections import front_edges

    head = front_edges(screen)["header"][32::side]
    edge = REAR[:, [2, 0, 1]] * sign
    x = head[:, 0] / abs(head[-1, 0])
    rows = roof_rows(x)
    grid(mesh, rows[2:], side > 0)
    spine = chain([(0, -1.32, 0.505), (0, -1.48, 0.45), (0, -1.72, 0.304), (0, AFT, 0.232)], 0.046)
    rear = np.insert(ROOF, 1, AFT, axis=1) * sign
    outline = np.vstack((rows[-1], edge[1:], rear[-2::-1], spine[-2:0:-1]))
    patch(mesh, outline, [glass[side, "back"]], np.stack((X, Y + 0.56 * Z), 1))


def tail_section():
    return np.vstack(
        (
            bottom(AFT),
            [(width(AFT, z), AFT, z) for z in SIDE_Z[1:]],
            np.insert(ROOF[::-1], 1, AFT, axis=1),
        )
    )


def cone_sections():
    """Survey rings shared by the hardware casting jig and station transport."""
    section = tail_section()
    rows = []
    for y in np.r_[np.linspace(AFT, -4.706, 42), -4.747, -4.779, -4.798, -4.808]:
        t = (AFT - y) / (AFT + 4.808)
        p = section.copy()
        p[:, 1] = y
        p[:, 0] *= 1 - 0.77 * t
        # Turn the skin back into the fin at the last frame, ahead of the tube.
        p[:, 0] *= np.sqrt(1 - .976 * max(0, (-y - 4.528) / .280) ** 2)
        p[:, 2] = (section[:, 2] + 0.23) * (1 - 0.48 * t) - 0.23
        # Taper the crown a little faster where it enters the dorsal fillet.
        p[:, 2] -= 0.045 * t * np.clip((section[:, 2] + 0.48) / 0.6, 0, 1)
        # P heel and foot triangulated in 0449/0469, opposite flank in
        # 0451/0453. The skin rolls under the lower longeron before the keel.
        z = p[:, 2]
        lower = np.clip((-z - 0.174) / 0.205, 0, 1)
        weight = np.clip((t - 0.002) / 0.17, 0, 1) * np.clip((0.91 - t) / 0.245, 0, 1)
        rake = lower**2 * (2.6 - 1.6 * lower)
        p[:, 0] *= 1 - weight * (0.117 + 0.059 * t) * rake
        # Locally fuller crown under the surveyed aerial foot.
        crown = np.clip(z / 0.19, 0, 1)
        p[:, 0] *= 1 - .42 * np.clip((-y - 4.54) / .22, 0, 1) * np.clip((z + .18) / .09, 0, 1)
        p[:, 2] += 0.033 * crown**2 * np.sin(np.pi * min(t / 0.29, 1))**2
        rows.append(np.vstack((p, p[-2:0:-1] * [-1, 1, 1])))
    return rows


def cone(assembly):
    """Taper both longerons, rounding the keel into a narrow empennage saddle."""
    mesh = assembly.group("Airframe", "cabin_exterior")("WhitePaint", "TailCone")
    rows = cone_sections()
    mesh.loft(rows, caps=False)
    # The lower flange projects aft under the rudder. Close its curved
    # return in short strips so a cap diagonal cannot bridge the hinge gap.
    rim = rows[-1]
    foot = np.vstack((rim[-9:], rim[:10]))
    ids = np.arange(len(foot))
    faces = np.column_stack((np.full(len(ids),len(foot)), ids, np.roll(ids,-1)))
    mesh.add(np.vstack((foot, rim[0] + .003*Z)), faces)
    grid(mesh, np.stack((rim[-9:-13:-1], rim[9:13]), axis=1))
    mesh.cap(rim[12:-11])

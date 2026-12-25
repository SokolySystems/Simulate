"""Exterior glazing, retainer sections and rubber on the moving and fixed apertures."""

import numpy as np
from canopy import SECTIONS, fair, mirror, retaining_strip, surround
from surfaces import triangles, unit

# Fixed aperture stations in mm, traced from the generic airframe in the
# aircraft frame. Keep the slight port and starboard asymmetry at the posts.
SCREEN = np.array([
    (0.02, 928.41, 346.32),
    (-471.32, 929.23, 297.22),
    (-520.74, 746.67, 224.56),
    (-532.87, 544.41, 175.46),
    (-533.11, 408.9, 163.68),
    (-533.14, 391.22, 193.14),
    (-533.36, 267.49, 499.51),
    (-533.32, 287.13, 562.36),
    (-533.25, 328.38, 603.6),
    (477.26, 927.58, 297.22),
    (520.15, 744.86, 224.56),
    (537.47, 542.54, 175.46),
    (537.23, 407.03, 163.68),
    (537.2, 389.35, 193.14),
    (536.99, 265.63, 499.51),
    (537.02, 285.27, 562.36),
    (537.09, 326.51, 603.6),
]) * 0.001
QUARTER_RIGHT = np.array([
    (523.55, -682.93, 383.64),
    (529.47, -663.3, 102.79),
    (519.62, -680.96, 83.15),
    (529.39, -712.4, 53.7),
    (517.37, -847.89, 53.7),
    (485.54, -1079.58, 53.7),
    (455.79, -1246.46, 83.15),
    (424.15, -1368.17, 132.25),
    (424.12, -1387.81, 193.14),
    (424.21, -1338.71, 255.98),
    (424.34, -1264.08, 346.32),
    (444.19, -1142.36, 409.17),
    (456.08, -1079.53, 409.17),
    (505.53, -877.33, 427.17),
    (517.6, -712.38, 443.95),
    (529.44, -682.94, 409.17),
]) * 0.001
BACK_RIGHT = np.array([
    (394.37, -1552.73, 144.04),
    (400.37, -1491.86, 202.95),
    (406.36, -1432.95, 281.51),
    (402.57, -1356.35, 389.53),
    (390.77, -1362.22, 432.74),
    (202.51, -1367.44, 453.19),
    (14.25, -1372.65, 473.64),
    (15.9, -1456.15, 439.99),
    (16.28, -1553.84, 394.95),
    (15.25, -1616.88, 362.03),
    (16.12, -1695.44, 316.86),
    (16.13, -1804.78, 246.86),
    (205.4, -1799.86, 236.34),
    (342.9, -1784.39, 204.92),
    (380.43, -1662.69, 175.46),
]) * 0.001
BACK_LEFT = np.array([
    (-29.67, -1455.76, 442.56),
    (-28.12, -1372.51, 473.43),
    (-216.37, -1365.69, 452.1),
    (-404.61, -1358.87, 430.77),
    (-402.64, -1354.95, 389.53),
    (-420.44, -1431.44, 281.3),
    (-420.55, -1492.39, 204.92),
    (-401.02, -1551.34, 144.04),
    (-383.53, -1661.35, 175.46),
    (-358.22, -1783.16, 204.92),
    (-220.77, -1799.11, 236.34),
    (-27.16, -1804.69, 247.01),
    (-30.09, -1695.36, 314.9),
    (-29.95, -1616.8, 362.03),
    (-29.84, -1553.95, 395.42),
]) * 0.001
QUARTER_LEFT = np.array([
    (-432.07, -1337.22, 255.98),
    (-431.94, -1262.59, 346.32),
    (-443.51, -1140.81, 409.17),
    (-461.08, -1077.93, 409.17),
    (-503.93, -875.57, 409.17),
    (-523.28, -710.56, 420.95),
    (-523.23, -681.11, 409.17),
    (-523.23, -681.11, 389.53),
    (-529.09, -661.46, 102.79),
    (-529.12, -681.09, 83.15),
    (-523.28, -710.56, 53.7),
    (-523.52, -846.08, 53.7),
    (-492.5, -1077.87, 53.7),
    (-461.37, -1244.86, 83.15),
    (-431.88, -1367.75, 132.66),
    (-432.15, -1386.32, 193.14),
]) * 0.001


def perimeter(side):
    """Door perimeter in 0435, 0457 and 0458. Dimensions are in millimetres."""
    arcs = [
        ((286, 187), (344, 190), (368, 219), (351, 271)),
        ((257, 446), (229, 503), (179, 534), (108, 531)),
        ((-395, 494), (-449, 490), (-484, 459), (-484, 402)),
        ((-484, 212), (-484, 167), (-459, 143), (-412, 148)),
    ]
    rim = []
    for i, arc in enumerate(arcs):
        a, b, c, d = np.array(arc)
        t = np.arange(8)[:, None] / 8
        rim.extend((1-t)**3 * a + 3*t*(1-t)**2 * b + 3*t**2*(1-t) * c + t**3 * d)
        rim.extend(np.linspace(d, arcs[(i + 1) % 4][0], 4, endpoint=False))
    return np.column_stack((np.full(len(rim), 539 * side), rim))[::side] * 0.001


def windscreen(points, normals):
    """Carry the windscreen, seal and sill together. Preserve the canopy header."""
    # The lower corner falls at y = 502 mm in the opposing 0435/0457 views.
    # Decrease the offset across the sill and up the post. The inverse
    # transpose of the deformation gradient carries the vertex normals.
    delta = np.array([0.0, 0.092, 0.046])
    span = np.array([0.47, 0.37])
    t = np.clip((points[:, 1:] - [0.410, 0.226]) / span, 0, 1)
    keep = 1 - t**2 * (3 - 2 * t)
    grad = -6 * t * (1 - t) * keep[:, ::-1] / span
    normal = normals.copy()
    normal[:, 1:] -= grad * ((normal @ delta) / (1 + grad @ delta[1:]))[:, None]
    return points + keep.prod(axis=1)[:, None] * delta, unit(normal)


def front(assembly):
    """Loft the windscreen and turn the four exterior retaining strips with it."""
    grid = fair([fair(mirror(row), 4) for row in SECTIONS], 3)
    u, v = np.gradient(grid, axis=(0, 1))
    normal = unit(np.cross(u, v))
    ids = np.arange(grid.size // 3).reshape(grid.shape[:2])
    faces = triangles(ids[:-1, :-1], ids[1:, :-1], ids[1:, 1:], ids[:-1, 1:])
    glass = assembly.group("Airframe", "cabin_glass")("CabinGlass")
    glass.add(grid, faces, normal.reshape(-1, 3))
    outer = assembly.group("Airframe/WindowSurrounds", "cabin_exterior")
    upper = fair(mirror([
        (0, .325, .798), (.155, .325, .798), (.286, .325, .798),
        (.38, .325, .798), (.423, .325, .798), (.477, .323, .762),
        (.502, .322, .698), (.522, .308, .651), (.534, .306, .619),
    ]), 4)
    retaining_strip(outer, upper, grid[-1], -unit(u[-1]), normal[-1])
    halves = []
    for i, side, rail in ((0, -1, SCREEN[1:9]), (-1, 1, SCREEN[9:])):
        sill = np.vstack([SCREEN[0], rail[:4]])
        sill[1] = sill[1] * [.981, 1, 1] - [0, .014, .024]
        halves.append(np.stack([
            np.interp(np.arange(33)/4, (0, 10/3, 5, 20/3, 8), column) for column in sill.T
        ], 1))
        edge, up = grid[:, i], -side * unit(v[:, i])
        post = rail[3:]
        seat = np.stack([np.interp(edge[:, 2], post[:, 2], col) for col in post.T], 1)
        seat -= np.maximum(.012 + ((seat - edge) * up).sum(1, keepdims=True), 0) * up
        retaining_strip(outer, seat, edge, up, normal[:, i])
    lower = np.vstack((halves[0][:0:-1], halves[1]))
    retaining_strip(outer, lower, grid[0], unit(u[0]), normal[0])
    for mesh in (glass, outer("WhitePaint"), outer("DoorSeal")):
        for j, pts in enumerate(mesh.points):
            mesh.points[j], mesh.normals[j] = windscreen(pts, mesh.normals[j])
    pane = glass.points[0].reshape(grid.shape)
    return np.vstack((pane[:-1, 0], pane[-1], pane[-2:0:-1, -1], pane[0, :0:-1]))


def corners(rim):
    """Turn each fixed side and aft pane into a single rounded opening."""
    normal = np.cross(rim, np.roll(rim, -1, axis=0)).sum(0)
    if normal @ (rim.mean(0) - [0, -.25, .22]) < 0:
        rim = rim[::-1]
    path = []
    for a, b, c in zip(np.roll(rim, 1, axis=0), rim, np.roll(rim, -1, axis=0)):
        p, q = a - b, c - b
        bend = unit(p) @ unit(q)
        if bend < -.97:
            path.append(b)
            continue
        start = b + p * min(.43, .044 / np.linalg.norm(p))
        end = b + q * min(.43, .044 / np.linalg.norm(q))
        for t in np.linspace(0, 1, 8 if bend > -.60 else 4):
            path.append((1 - t)**2 * start + 2*t*(1 - t)*b + t*t*end)
    return np.array(path)


def pane(assembly, host, rim, aft=False):
    """Share the glass rim with the sheet cut and its seal."""
    glass = assembly.group(host, "cabin_glass")("CabinGlass")
    outer = assembly.group(host + "/WindowSurrounds", "cabin_exterior")
    ids = np.arange(len(rim))
    faces = np.stack((ids, np.roll(ids, -1), np.full_like(ids, len(rim))), 1)
    glass.add(np.vstack((rim, rim.mean(0))), faces)
    tangent = unit(np.roll(rim, -1, axis=0) - np.roll(rim, 1, axis=0))
    normal = unit(np.cross(rim, np.roll(rim, -1, axis=0)).sum(0))
    inward = unit(np.cross(normal, tangent))
    normals = np.broadcast_to(normal, rim.shape)
    metal = [(-.012, -.005), (.001, -.005), (.001, .002), (-.011, .001)]
    seal = [(-.004, -.006), (.006, -.005), (.007, .001), (.004, .004), (-.004, .003)]
    if aft:
        # 0467 shows one low moulding flush with the sheet at the quarter light.
        seal = [(-.003, -.004), (.003, -.003), (.003, .0007),
                (.001, .0015), (-.003, .001)]
    else:
        surround(outer("WhitePaint"), rim, inward, normals, metal, closed=True)
    rubber = outer("QuarterSeal" if aft else "DoorSeal")
    surround(rubber, rim, inward, normals, seal, closed=True)
    return rim


def aft_corner(side, back):
    """Roll the lower corner of the rear wrap over the baggage doubler.

    The edge in 0467 crosses the crown as well as the side. The transverse
    stations below are relative to the centre plane and shared by both sides.
    """
    turn = np.array([
        (403, -1551, 155), (401, -1575, 149), (400, -1596, 146),
        (399, -1616, 147), (396, -1646, 152), (389, -1689, 162),
        (382, -1721, 174), (369, -1753, 190), (347, -1780, 204),
        (318, -1802, 212), (276, -1817, 218), (228, -1826, 222),
        (162, -1831, 226), (91, -1834, 232),
    ]) * [side*.001, .001, .001]
    rim = back if side < 0 else back[::-1]
    # Start at the crown, running outboard down the sloping post.
    i = np.argmax(rim[:, 2])
    rim = np.roll(rim, -i, axis=0)
    j = np.argmin(rim[:, 2])
    k = np.flatnonzero(np.abs(rim[j:, 0]) < .04)[0] + j
    foot = rim[k].copy()
    foot[1:] = (-1.831, .240)
    return corners(np.vstack((rim[:j], turn, foot, rim[k+1:])))


def glazing(assembly):
    """Build all seven panes directly on their respective hosts."""
    glass = {"screen": front(assembly)}
    for side, hand, rear, back in (
        (-1, "Left", QUARTER_LEFT, BACK_LEFT), (1, "Right", QUARTER_RIGHT, BACK_RIGHT),
    ):
        glass[side, "door"] = pane(assembly, "Airframe/Doors/" + hand, perimeter(side))
        glass[side, "rear"] = pane(assembly, "Airframe", corners(rear))
        glass[side, "back"] = pane(assembly, "Airframe", aft_corner(side, back), True)
    return glass

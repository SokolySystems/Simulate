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
    (523.55, -603, 383.64),
    (529.47, -591, 157),
    (519.62, -599, 130),
    (529.39, -621, 118),
    (517.37, -847.89, 102),
    (485.54, -1079.58, 83),
    (455.79, -1246.46, 83.15),
    (424.15, -1368.17, 132.25),
    (424.12, -1387.81, 193.14),
    (424.21, -1338.71, 255.98),
    (424.34, -1264.08, 346.32),
    (444.19, -1142.36, 409.17),
    (456.08, -1079.53, 409.17),
    (505.53, -877.33, 427.17),
    (517.6, -644, 443.95),
    (529.44, -605, 409.17),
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
    (-523.28, -643, 420.95),
    (-523.23, -607, 409.17),
    (-523.23, -603, 389.53),
    (-529.09, -591, 157),
    (-529.12, -599, 130),
    (-523.28, -621, 118),
    (-523.52, -846.08, 102),
    (-492.5, -1077.87, 83),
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
    if side > 0:
        # Lower front corner seen past the right post in 0393 and 0403.
        arcs[0] = ((293, 118), (367, 116), (388, 143), (365, 221))
    else:
        arcs[0] = ((286, 199), (344, 201), (368, 226), (351, 271))
        arcs[2] = ((-383, 494), (-436, 490), (-458, 459), (-458, 402))
        arcs[3] = ((-458, 223), (-458, 178), (-438, 162), (-389, 163))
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
    # The 0416 and 0417 sight lines constrain height as a function of
    # depth. Bring the glass back into the wrap before the side handholds.
    sections = SECTIONS.copy()
    sections[0, :, 1:] = [
        (.8642, .2798), (.8627, .2736), (.8385, .2604), (.7653, .2376),
        (.6726, .2128), (.591, .195), (.5652, .1913), (.4836, .1783), (.410, .169),
    ]
    sections[1, :7, 1] = [.796, .787, .755, .693, .625, .566, .515]
    # The interior header is a foreground edge. Extend the pane behind
    # it along the 0404 and 0405 sight lines, turning only at the wing.
    sections[-1] = [
        (0, .355, .800), (.153, .354, .799), (.281, .351, .797),
        (.368, .345, .794), (.421, .339, .791), (.465, .335, .780),
        (.496, .332, .748), (.520, .329, .681), (.532, .327, .613),
    ]
    sections[-2, :, 1:] = [
        (.516, .718), (.514, .715), (.510, .705), (.503, .689),
        (.485, .664), (.452, .638), (.403, .609), (.338, .574), (.283, .538),
    ]
    rails = np.array([mirror(row) for row in sections])
    # 0416 and 0417 show a similar plan radius but different sill heights
    # on either side of the panel. Keep the port handhold clear (0435).
    rails[0, 9:, 1:] = [
        (.8624, .2798), (.8421, .2649), (.7638, .2323), (.6759, .2009),
        (.6019, .1744), (.5666, .147), (.4834, .1154), (.410, .0946),
    ]
    grid = fair([fair(row, 4) for row in rails], 3)
    u, v = np.gradient(grid, axis=(0, 1))
    normal = unit(np.cross(u, v))
    ids = np.arange(grid.size // 3).reshape(grid.shape[:2])
    faces = triangles(ids[:-1, :-1], ids[1:, :-1], ids[1:, 1:], ids[:-1, 1:])
    glass = assembly.group("Airframe", "cabin_glass")("CabinGlass")
    glass.add(grid, faces, normal.reshape(-1, 3))
    outer = assembly.group("Airframe/WindowSurrounds", "cabin_exterior")
    # A short rolled trim replaces the broad triangular corner infill.
    # There is already a continuous sheet from this rim to the roof.
    along = -unit(u[-1])
    surround(outer("WhitePaint"), grid[-1], along, normal[-1],
             [(-.009, -.002), (-.009, .002), (.002, .003), (.002, -.001)])
    surround(outer("DoorSeal"), grid[-1], along, normal[-1],
             [(.001, -.002), (.001, .002), (.004, .001), (.004, -.002)])
    for i, side, rail in ((0, -1, SCREEN[1:9]), (-1, 1, SCREEN[9:])):
        edge, up = grid[:, i], -side * unit(v[:, i])
        post = rail[3:]
        seat = np.stack([np.interp(edge[:, 2], post[:, 2], col) for col in post.T], 1)
        seat -= np.maximum(.012 + ((seat - edge) * up).sum(1, keepdims=True), 0) * up
        retaining_strip(outer, seat, edge, up, normal[:, i])
    lower = grid[0] - .012 * unit(u[0])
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
    if aft:
        # A flush sheet edge with a narrow grey seal, no projecting frame.
        seal = [(-.002, -.003), (.001, -.003), (.001, .001), (-.002, .0008)]
    else:
        metal = [(-.013, -.003), (.001, -.003), (.001, .002), (-.013, .002)]
        seal = [(-.015, -.003), (-.012, -.003), (-.012, .001), (-.015, .001)]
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
        glass[side, "rear"] = pane(assembly, "Airframe", corners(rear), True)
        glass[side, "back"] = pane(assembly, "Airframe", aft_corner(side, back), True)
    return glass

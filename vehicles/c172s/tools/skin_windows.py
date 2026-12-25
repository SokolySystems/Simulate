"""Exterior glazing, retainer sections and rubber on the moving and fixed apertures."""

import numpy as np
from canopy import fair, mirror, surround
from surfaces import triangles, unit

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


def screen_grid():
    """One wrapped sheet. The outside sill and the inside header use the same edge loops."""
    # Controls in finished aircraft millimetres. The centre section follows the
    # measured change of slope from the deck to the wing, with the origin fixed
    # by the sill rays. Keep the lateral turn in the sheet, clear of the glazing bar.
    controls = np.array([
        [(0,864.5,280), (181,863,274), (340,840,261), (439,781,245), (495,711,232),
         (522,651,226), (534,607,223), (539,557,220), (540,502,215)],
        [(0,728,424), (178,726,420), (316,706,408), (411,668,385), (473,615,363),
         (510,557,352), (527,503,347), (535,455,343), (537,436,338)],
        [(0,554,555), (170,552,552.6), (302,541,546), (392,521,536.5), (454,486,519.5),
         (495,440,503.2), (518,388,490.6), (531,340,479), (534,306,469)],
        [(0,336,651), (153,335,650.7), (281,333,649.2), (368,330,646.8), (422,327,643),
         (466,324,637.1), (496,321,628.9), (519,317,619.6), (532,312,609)],
    ], dtype=float)
    rails = np.array([mirror(row) for row in controls])
    rails[0, 9:] = [
        (181,863,280), (340,844,268.3), (442,778,238.6), (493,713,219),
        (516,665,202), (530,617,179), (536,561,157), (539,502,141),
    ]
    rails[1, 11:, 2] -= [5, 10, 18, 24, 31, 38]
    rails[1, -3:, 1] += [7, 22, 39]
    bars = np.array([fair(row, 4) for row in rails]) * .001
    # A cubic along each meridian shares both tangents through the wrap.
    t = np.linspace(0, 1, 13)[:, None, None]
    pane = ((1-t)**3 * bars[0] + 3*t*(1-t)**2 * bars[1]
            + 3*t*t*(1-t) * bars[2] + t**3 * bars[3])
    # Continue on the existing crown. The lower edge of the interior strip
    # in 0403–05 is forward of the seal even at the starboard shoulder.
    from skin_body import RAIL, roof_section

    x = pane[-1, :, 0] / pane[-1, -1, 0]
    a, b, c = (roof_section(x, *row) for row in RAIL[:3])
    radius = np.abs(b[:, 0])
    recess = .024 + .022 * (np.minimum(radius / .37, 1.) ** 2)
    bend = np.clip((radius - .42) / .118, 0, 1)
    recess *= np.sqrt(np.maximum(0, 1 - bend**2))
    # Split the last interval at the ends to keep the shared corners distinct.
    join = b + (.45 * bend**3)[:, None] * (a - b)
    header = b + (recess / .08)[:, None] * (c - b)
    return np.concatenate((pane, [a, join, header]))


def windscreen_grid():
    """Carry the clear meridians over the printed band to the roof seam."""
    from skin_body import roof_rows

    pane = screen_grid()
    head = pane[-1]
    rows = roof_rows(head[:, 0] / head[-1, 0])
    stop = rows[2]
    run = head[:, 1] - stop[:, 1]
    # Hermite tangents follow the clear sheet and the first metal bay.
    m0 = (head[:, 2] - pane[-2, :, 2]) / (pane[-2, :, 1] - head[:, 1])
    m1 = (rows[3][:, 2] - stop[:, 2]) / (stop[:, 1] - rows[3][:, 1])
    for row in rows[:2]:
        t = (head[:, 1] - row[:, 1]) / run
        height = (head[:, 2] + (stop[:, 2] - head[:, 2]) * t**2 * (3 - 2*t)
                  + run * t * (1-t) * ((1-t) * m0 - t * m1))
        # Both ends are shared with the door rail.
        row[1:-1, 2] = height[1:-1]
    return np.concatenate((pane, rows[:3]))


def print_border(mesh, sheet, normal):
    """Close a thin black backing on the cabin side of the continuous outside face."""
    from skin_mesh import grid

    def rim(p):
        return np.vstack((p[:-1, 0], p[-1, :-1], p[:0:-1, -1], p[0, :0:-1]))

    front = sheet - .001 * normal
    back = sheet - .00165 * normal
    grid(mesh, front, reverse=True)
    grid(mesh, back)
    grid(mesh, [rim(front), rim(back)], reverse=True, wrap=True)


def front(assembly):
    """Seat a single pane under flush retainers. Roll the sill onto the cowl deck."""
    from skin_sections import section_offsets
    from skin_mesh import stud
    from skin_body import crown

    sheet = windscreen_grid()
    grid = sheet[:-3]
    u, v = np.gradient(sheet, axis=(0, 1))
    normal = unit(np.cross(u, v))
    ids = np.arange(sheet.size // 3).reshape(sheet.shape[:2])
    faces = triangles(ids[:-1, :-1], ids[1:, :-1], ids[1:, 1:], ids[:-1, 1:])
    glass = assembly.group("Airframe", "cabin_glass")("CabinGlass")
    glass.add(sheet, faces, normal.reshape(-1, 3))
    bond = assembly.group("Airframe", "cabin_exterior")("HeaderBond")
    print_border(bond, sheet[-4:], normal[-4:])
    outer = assembly.group("Airframe/WindowSurrounds", "cabin_exterior")
    for edge, along, n in [
        (grid[:, 0], unit(v[:-3, 0]), normal[:-3, 0]),
        (grid[:, -1], -unit(v[:-3, -1]), normal[:-3, -1]),
    ]:
        surround(outer("WhitePaint"), edge, along, n,
                 [(-.008, -.002), (-.008, .001), (.002, .002), (.002, -.002)])
        surround(outer("DoorSeal"), edge, along, n,
                 [(.001, -.002), (.001, .0015), (.004, .001), (.004, -.002)])
    sill = grid[0]
    deck = mirror(crown())
    deck[:, 0] += section_offsets(deck)
    slope = unit(deck - sill)
    n = unit(np.cross(v[0], slope))
    surround(outer("WhitePaint"), sill, slope, n,
             [(-.002, -.003), (-.002, .0015), (.004, .002), (.033, .001), (.033, -.002)])
    surround(outer("DoorSeal"), sill, slope, n,
             [(-.005, -.002), (-.005, .001), (-.001, .001), (-.001, -.002)])
    for p, axis in zip((sill + .018 * slope)[::2], n[::2]):
        stud(outer("Enamel"), p + .0015 * axis, axis, .003)
    # The shell is built in pre-fairing coordinates. Back out its width
    # correction once, including the normal map, before joining the apron.
    for mesh in (glass, bond, outer("WhitePaint"), outer("DoorSeal"), outer("Enamel")):
        for j, p in enumerate(mesh.points):
            x = p[:, 0].copy()
            for _ in range(5):
                p[:, 0] = x - section_offsets(p)
            grad = np.column_stack([(section_offsets(p+h) - section_offsets(p-h)) / .0002
                                    for h in .0001 * np.eye(3)])
            mesh.normals[j] = unit(mesh.normals[j] + grad * mesh.normals[j][:, :1])
    pane = glass.points[0].reshape(sheet.shape)[:-3]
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

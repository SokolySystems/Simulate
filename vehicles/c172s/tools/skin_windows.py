"""Exterior glazing, retainer sections and rubber on the moving and fixed apertures."""

import numpy as np
from canopy import fair, mirror, surround
from surfaces import triangles, unit

def perimeter(side):
    """Door perimeter in 0435, 0457 and 0458. Dimensions are in millimetres."""
    arcs = [
        ((286, 187), (344, 190), (368, 219), (351, 271)),
        ((257, 446), (229, 503), (179, 534), (108, 531)),
        ((-395, 494), (-449, 490), (-484, 459), (-484, 402)),
        ((-484, 212), (-484, 167), (-459, 143), (-412, 148)),
    ]
    # Use the same measured port tangencies for both leaves.
    arcs[0] = ((286, 199), (344, 201), (368, 226), (351, 271))
    arcs[2] = ((-407, 494), (-465, 490), (-490, 459), (-490, 402))
    arcs[3] = ((-490, 223), (-490, 176), (-463, 159), (-389, 163))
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
    # The final pane and its retaining strip share the transported root section.
    outer = assembly.group("Airframe/WindowSurrounds", "cabin_exterior")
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
    for mesh in (glass, outer("WhitePaint"), outer("DoorSeal"), outer("Enamel")):
        for j, p in enumerate(mesh.points):
            x = p[:, 0].copy()
            for _ in range(5):
                p[:, 0] = x - section_offsets(p)
            grad = np.column_stack([(section_offsets(p+h) - section_offsets(p-h)) / .0002
                                    for h in .0001 * np.eye(3)])
            mesh.normals[j] = unit(mesh.normals[j] + grad * mesh.normals[j][:, :1])
    pane = glass.points[0].reshape(sheet.shape)[:-3]
    return np.vstack((pane[:-1, 0], pane[-1], pane[-2:0:-1, -1], pane[0, :0:-1]))


def pane(assembly, host, rim):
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
    metal = [(-.013, -.003), (.001, -.003), (.001, .002), (-.013, .002)]
    seal = [(-.015, -.003), (-.012, -.003), (-.012, .001), (-.015, .001)]
    surround(outer("WhitePaint"), rim, inward, normals, metal, closed=True)
    surround(outer("DoorSeal"), rim, inward, normals, seal, closed=True)
    return rim


def glazing(assembly):
    """Install the forward glazing. Rear panes use the finished station frame."""
    glass = {"screen": front(assembly)}
    for side, hand in ((-1, "Left"), (1, "Right")):
        glass[side, "door"] = pane(assembly, "Airframe/Doors/" + hand, perimeter(side))
    return glass


def fair_screen(assembly, glass):
    """Replace the forming jig once its mating sheets are in aircraft coordinates."""
    from skin_screen import install

    install(assembly, glass)

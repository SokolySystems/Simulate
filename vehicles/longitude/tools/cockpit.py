"""The flight deck: panel, screens, pedestal, consoles, controls, seats and lining.

Layout from the labelled flight-deck photograph in the Business & Commercial Aviation pilot
report: three landscape displays, four portrait touch controllers, a standby display between the
guidance panel and the centre display, and a display controller at each end of the glareshield.
Positions are ESTIMATES placed from the eye point and the windscreen; no source dimensions them.
"""
import math

import shape as S
from shape import AC_S, Part, tube

EYE = (0.52, 3.42, 0.61)
PIVOT_Z = -0.62  # foot of the control column

# name, centre (x, s, z), active width and height, tilt back from vertical in degrees, turn
# towards the pilot in degrees.
SCREENS = [
    ("pfd_left", (-0.52, 2.670, 0.075), 0.3024, 0.189, 8, 0),
    ("mfd_center", (0.0, 2.674, 0.025), 0.3024, 0.189, 8, 0),
    ("pfd_right", (0.52, 2.670, 0.075), 0.3024, 0.189, 8, 0),
    ("standby", (0.0, 2.656, 0.176), 0.110, 0.072, 8, 0),
    ("controller_pedestal_left", (-0.075, 2.83, -0.235), 0.090, 0.150, 52, 0),
    ("controller_pedestal_right", (0.075, 2.83, -0.235), 0.090, 0.150, 52, 0),
    ("controller_outboard_left", (-0.80, 2.86, -0.150), 0.090, 0.150, 55, 0),
    ("controller_outboard_right", (0.80, 2.86, -0.150), 0.090, 0.150, 55, 0),
    ("guidance_panel", (0.0, 2.722, 0.300), 0.420, 0.045, 4, 0),
    ("pfd_controller_left", (-0.52, 2.722, 0.300), 0.150, 0.042, 4, 0),
    ("pfd_controller_right", (0.52, 2.722, 0.300), 0.150, 0.042, 4, 0),
]

# Pixels of each picture by the size of its screen. Any size works; keep the screen's shape,
# or the picture stretches.
PIXELS = {
    (0.3024, 0.189): (1152, 720), (0.110, 0.072): (1100, 720), (0.090, 0.150): (432, 720),
    (0.420, 0.045): (1400, 150), (0.150, 0.042): (1000, 280),
}


def at(x, s, z):
    """Model coordinates of a point given by its station."""
    return (x, AC_S - s, z)


def box(part, x0, x1, s0, s1, z0, z1):
    """An axis-aligned box."""
    c = [at(x, s, z) for z in (z0, z1) for x, s in ((x0, s0), (x1, s0), (x1, s1), (x0, s1))]
    for q in ((0, 1, 2, 3), (7, 6, 5, 4), (0, 4, 5, 1), (1, 5, 6, 2), (2, 6, 7, 3), (3, 7, 4, 0)):
        part.poly([c[i] for i in q])


def prism(part, outline, x0, x1):
    """A side profile of (station, height) points extruded from x0 to x1."""
    a, b = [at(x0, *p) for p in outline], [at(x1, *p) for p in outline]
    part.poly(a)
    part.poly(b[::-1])
    for i in range(len(a)):
        j = (i + 1) % len(a)
        part.poly([a[i], b[i], b[j], a[j]])


def slab(part, centre, w, h, tilt, forward=0.0):
    """A flat face looking aft and, by its tilt, up: corners from top left, anticlockwise."""
    x, s, z = centre
    t = math.radians(tilt)
    up = (0.0, -math.sin(t), math.cos(t))  # in (x, station, z): the top leans forward
    out = (0.0, math.cos(t), math.sin(t))
    corner = lambda a, b: at(x + a * w / 2, s + up[1] * b * h / 2 - out[1] * forward, z + up[2] * b * h / 2 - out[2] * forward)
    part.poly([corner(-1, 1), corner(-1, -1), corner(1, -1), corner(1, 1)])


def inside(part, margin=0.94):
    """Cuts a part at close stations and draws in whatever would pierce the cabin wall."""
    faces = [[part.v[i] for i in t] for t in part.t]
    part.v, part.t = [], []
    for face in faces:
        lo, hi = (f(AC_S - p[1] for p in face) for f in (min, max))
        cuts = [0.15 * k for k in range(int(lo / 0.15), int(hi / 0.15) + 1) if lo < 0.15 * k < hi]
        for edge in cuts:
            ahead, face = S.split(face, lambda p: p[1] - (AC_S - edge))
            if len(ahead) > 2:
                part.poly([held(p, margin) for p in ahead])
        if len(face) > 2:
            part.poly([held(p, margin) for p in face])
    return part


def held(p, margin):
    """The point moved sideways, and vertically if need be, to lie within the wall."""
    top, bottom, half = S.lerp(S.BODY, AC_S - p[1])
    top, bottom = top + S.Z0, bottom + S.Z0
    mid = (top + bottom) / 2
    reach = margin * (top - bottom) / 2
    z = max(mid - reach, min(mid + reach, p[2]))
    limit = margin * half * math.sqrt(max(0.0, 1 - ((z - mid) / (reach / margin)) ** 2))
    return (max(-limit, min(limit, p[0])), p[1], z)


def displays():
    """Each screen as a face of its own in a dark bezel, named for the unit that will draw it."""
    out = []
    bezel = Part("Cockpit/Bezels", "cabin_interior", "Dark")
    for name, centre, w, h, tilt, _ in SCREENS:
        face = Part(f"Cockpit/Displays/{name}/print", "display_surface", "Screen")
        slab(face, centre, w, h, tilt)
        face.uv = [(0, 0), (0, 1), (1, 1), (1, 0)]
        face.pixels = PIXELS[(w, h)]
        out.append(face)
        x, s, z = centre
        t = math.radians(tilt)
        m, d = 0.012, 0.030
        ring = [(a * (w / 2 + e), b * (h / 2 + e), f) for e, f in ((0, 0), (m, 0), (m, d)) for a, b in ((-1, 1), (1, 1), (1, -1), (-1, -1))]
        pt = [at(x + a, s - math.sin(t) * b - math.cos(t) * f, z + math.cos(t) * b - math.sin(t) * f) for a, b, f in ring]
        for k in (0, 4):
            for i in range(4):
                j = (i + 1) % 4
                bezel.poly([pt[k + i], pt[k + 4 + i], pt[k + 4 + j], pt[k + j]])
        if name.startswith("controller"):
            for i in (-1, 0, 1):
                b = -h / 2 - 0.030
                base = (x + i * 0.030, s - math.sin(t) * b, z + math.cos(t) * b)
                tube(bezel, at(*base), at(base[0], base[1] + math.cos(t) * 0.016, base[2] + math.sin(t) * 0.016), 0.009)
    return out + [bezel]


def structure():
    """Panel, glareshield, pedestal, consoles, floor and the aft bulkhead."""
    panel = Part("Cockpit/Panel", "cabin_interior", "Panel")
    prism(panel, [(2.63, 0.25), (2.685, -0.19), (2.60, -0.24), (2.40, -0.24), (2.40, 0.25)], -0.80, 0.80)
    shield = Part("Cockpit/Glareshield", "cabin_interior", "Leather")
    prism(shield, [(2.20, 0.275), (2.56, 0.345), (2.70, 0.335), (2.705, 0.264), (2.40, 0.25), (2.20, 0.24)], -0.76, 0.76)
    pedestal = Part("Cockpit/Pedestal", "cabin_interior", "Panel")
    prism(pedestal, [(2.62, -0.20), (2.72, -0.16), (2.93, -0.335), (3.62, -0.36), (3.62, -0.62), (2.62, -0.62)], -0.165, 0.165)
    sides = Part("Cockpit/SideConsoles", "cabin_interior", "Panel")
    for a, b in ((-0.95, -0.72), (0.72, 0.95)):
        prism(sides, [(2.62, -0.22), (2.74, -0.08), (2.98, -0.245), (3.95, -0.26), (3.95, -0.62), (2.62, -0.62)], a, b)
    floor = Part("Cockpit/Floor", "cabin_interior", "Carpet")
    box(floor, -0.86, 0.86, 1.95, 4.35, -0.66, -0.62)
    box(floor, -0.80, 0.80, 4.35, 11.6, -0.90, -0.86)
    wall = Part("Cockpit/Bulkhead", "cabin_interior", "Lining")
    for x0, x1 in ((-0.98, -0.34), (0.34, 0.98)):
        box(wall, x0, x1, 4.33, 4.37, -0.62, 0.72)
    overhead = Part("Cockpit/Overhead", "cabin_interior", "Panel")
    box(overhead, -0.17, 0.17, 3.05, 3.42, 0.865, 0.90)
    return [inside(p) for p in (panel, shield, pedestal, sides, floor, wall, overhead)]


def lining():
    """The inside of the cabin wall, with the same window openings as the skin."""
    wall = Part("Cockpit/Lining", "cabin_interior", "Lining")
    n = 48
    stations = [2.06 + 0.12 * i for i in range(21)] + [4.6 + 0.3 * i for i in range(24)]
    rows = []
    for s in stations:
        rim = S.ring(s, n)
        zc = (rim[0][2] + rim[n // 2][2]) / 2
        rows.append([(x * 0.955, y, zc + (z - zc) * 0.955) for x, y, z in rim])
    holes = {k: [h for m, h in S.holes(k) if m == "Glass"] for k in (1, -1)}
    for i in range(len(stations) - 1):
        for j in range(n):
            pieces = [[rows[i][j], rows[i + 1][j], rows[i + 1][j + 1], rows[i][j + 1]]]
            for hole in holes[1 if j < n / 2 else -1]:
                if max(p[0] for p in hole) < stations[i] or min(p[0] for p in hole) > stations[i + 1]:
                    continue
                kept = []
                for piece in pieces:
                    kept += S.cut(piece, hole)[0]
                pieces = kept
            for piece in pieces:
                wall.poly(piece)
    return [wall, reveals(holes)]


def side_of(rim, z):
    """Half width of a cross-section at a height, or None above and below it."""
    for p, q in zip(rim, rim[1 : len(rim) // 2 + 1]):
        if q[2] <= z <= p[2] and p[2] > q[2]:
            return p[0] + (q[0] - p[0]) * (p[2] - z) / (p[2] - q[2])
    return None


def reveals(holes):
    """Closes the gap between skin and lining around each window."""
    part = Part("Cockpit/WindowReveals", "cabin_interior", "Lining")
    for side, outlines in holes.items():
        for hole in outlines:
            edge = []
            for (s0, z0), (s1, z1) in zip(hole, hole[1:] + hole[:1]):
                n = max(1, math.ceil(math.hypot(s1 - s0, z1 - z0) / 0.06))
                edge += [(s0 + (s1 - s0) * k / n, z0 + (z1 - z0) * k / n) for k in range(n)]
            middle = [sum(p[k] for p in edge) / len(edge) for k in (0, 1)]
            pairs = []
            for s, z in edge:
                rim = S.ring(s, 96)
                zc = (rim[0][2] + rim[48][2]) / 2
                outer = side_of(rim, z)
                inner = side_of([(x * 0.955, y, zc + (h - zc) * 0.955) for x, y, h in rim], z)
                closed = outer is not None and inner is not None
                pairs.append((at(side * outer, s, z), at(side * inner, s, z)) if closed else None)
            for i, a in enumerate(pairs):
                b = pairs[(i + 1) % len(pairs)]
                if a is None or b is None:
                    continue
                quad = [a[0], b[0], b[1], a[1]]
                u, v = ([quad[k][j] - quad[0][j] for j in range(3)] for k in (1, 3))
                towards = (0, AC_S - middle[0] - quad[0][1], middle[1] - quad[0][2])
                facing = (u[2] * v[0] - u[0] * v[2]) * towards[1] + (u[0] * v[1] - u[1] * v[0]) * towards[2]
                part.poly(quad if facing > 0 else quad[::-1])
    return part


def seat(name, x, s, z, width=0.50, facing=1):
    """A leather seat; facing 1 looks forward."""
    p = Part(name, "cabin_interior", "Cream")
    side = lambda pts: [(s + facing * a, z + b) for a, b in pts][:: facing]
    prism(p, side([(-0.24, 0.0), (0.24, 0.0), (0.24, 0.13), (-0.20, 0.16), (-0.26, 0.10)]), x - width / 2, x + width / 2)
    prism(p, side([(0.17, 0.12), (0.30, 0.10), (0.42, 0.68), (0.33, 0.72), (0.24, 0.50)]), x - width * 0.46, x + width * 0.46)
    prism(p, side([(0.33, 0.70), (0.42, 0.69), (0.44, 0.90), (0.36, 0.90)]), x - 0.13, x + 0.13)
    for k in (-1, 1):
        a = x + k * (width / 2 + 0.03)
        prism(p, side([(-0.12, 0.28), (0.26, 0.28), (0.26, 0.33), (-0.12, 0.33)]), a - 0.03, a + 0.03)
    leg = Part(name + "Base", "cabin_interior", "Dark")
    floor = -0.62 if s < 4.3 else -0.86
    box(leg, x - 0.15, x + 0.15, s - 0.18, s + 0.18, floor, z)
    return [p, leg]


def joint(channel, origin, axis, per_unit, rest=0.0, slides=False):
    """One entry of a control's joint chain, outermost first."""
    return (channel, origin, axis, per_unit, rest, slides)


def yokes():
    """Two linked control columns: the column pitches at the floor, the wheel turns on it."""
    out = []
    for name, x in (("Left", -0.52), ("Right", 0.52)):
        pitch = joint("pitch", at(x, 2.86, PIVOT_Z), (1, 0, 0), 0.16)
        column = Part(f"Cockpit/Controls/Column{name}", "cockpit_control", "Dark", [pitch])
        tube(column, at(x, 2.86, PIVOT_Z), at(x, 2.86, -0.12), 0.028)
        tube(column, at(x, 2.86, -0.12), at(x, 2.98, -0.11), 0.024)
        hub = at(x, 2.98, -0.11)
        wheel = Part(f"Cockpit/Controls/Yoke{name}", "cockpit_control", "Leather", [pitch, joint("roll", hub, (0, 1, 0), 1.15)])
        path = [(-0.155, 0.10), (-0.165, 0.02), (-0.145, -0.05), (-0.07, -0.045), (0.0, 0.0), (0.07, -0.045), (0.145, -0.05), (0.165, 0.02), (0.155, 0.10)]
        for a, b in zip(path, path[1:]):
            tube(wheel, at(x + a[0], 2.985, -0.11 + a[1]), at(x + b[0], 2.985, -0.11 + b[1]), 0.016)
        box(wheel, x - 0.045, x + 0.045, 2.965, 3.005, -0.145, -0.075)
        out += [column, wheel]
    return out


def levers():
    """Thrust levers, speedbrake, flap and gear handles, pedals and the steering tiller."""
    out = []
    for i, x in ((0, -0.028), (1, 0.028)):
        hinge = joint(f"throttle_{i}", at(x, 3.13, -0.42), (1, 0, 0), -0.80)
        p = Part(f"Cockpit/Controls/Thrust{i + 1}", "cockpit_control", "Metal", [hinge])
        tube(p, at(x, 3.13, -0.40), at(x, 3.19, -0.225), 0.009)
        box(p, x - 0.022, x + 0.022, 3.165, 3.215, -0.235, -0.195)
        out.append(p)
    flap = Part("Cockpit/Controls/FlapHandle", "cockpit_control", "Dark", [joint("flap_angle", at(0.115, 3.16, -0.42), (1, 0, 0), 0.85 / 35)])
    tube(flap, at(0.115, 3.16, -0.40), at(0.115, 3.09, -0.27), 0.007)
    box(flap, 0.095, 0.135, 3.07, 3.10, -0.275, -0.255)
    brake = Part("Cockpit/Controls/SpeedbrakeHandle", "cabin_interior", "Dark")
    tube(brake, at(-0.115, 3.16, -0.40), at(-0.115, 3.09, -0.27), 0.007)
    box(brake, -0.13, -0.10, 3.07, 3.10, -0.28, -0.25)
    gear = Part("Cockpit/Controls/GearHandle", "cockpit_control", "Dark", [joint("gear_lever", at(0.245, 2.62, -0.05), (1, 0, 0), 0.75, 1.0)])
    tube(gear, at(0.245, 2.64, -0.05), at(0.245, 2.70, -0.10), 0.007)
    tube(gear, at(0.232, 2.70, -0.10), at(0.258, 2.70, -0.10), 0.024, 16)
    out += [flap, brake, gear]
    for seat_x in (-0.52, 0.52):
        for side, k in (("L", -1), ("R", 1)):
            x = seat_x + k * 0.11
            p = Part(f"Cockpit/Controls/Pedal{'Left' if seat_x < 0 else 'Right'}{side}", "cockpit_control", "Dark", [joint("yaw", at(x, 2.5, -0.5), (0, 1, 0), k * 0.07, 0.0, True)])
            box(p, x - 0.045, x + 0.045, 2.47, 2.49, -0.53, -0.37)
            out.append(p)
    tiller = Part("Cockpit/Controls/Tiller", "cockpit_control", "Dark", [joint("yaw", at(-0.83, 3.12, -0.2), (0, 0, 1), -1.0)])
    tube(tiller, at(-0.83, 3.12, -0.25), at(-0.83, 3.12, -0.19), 0.012)
    tube(tiller, at(-0.83, 3.07, -0.19), at(-0.83, 3.19, -0.19), 0.013)
    return out + [tiller]


def build():
    """Every part of the interior."""
    out = structure() + lining() + displays() + yokes() + levers()
    for name, x in (("Left", -0.52), ("Right", 0.52)):
        out += seat(f"Cockpit/Seat{name}", x, 3.50, -0.24)
    for row, (s, facing) in enumerate(((5.75, -1), (7.25, 1), (8.35, -1), (9.85, 1))):
        for name, x in (("Left", -0.50), ("Right", 0.50)):
            out += seat(f"Cabin/Seat{row + 1}{name}", x, s, -0.48, 0.52, facing)
    return out

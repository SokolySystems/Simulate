"""Engine cowling, duct lips and rotating propeller. See IMG_0436–41, 0457 and 0459–62."""

import numpy as np
from skin_body import crown, firewall, FW
from skin_mesh import Cast, grid, joint, patch, stud
from surfaces import X, Y, Z, circle, rounded, unit, catmull_rom
from stations import INCH

SPLIT = 0.050
BOWL = 1.864


def section(y, upper):
    """Fair the wide deck and lower keel independently. Both end at the same split."""
    t = (y - FW) / (BOWL - FW)
    r = crown() if upper else firewall()
    w = 0.533 - 0.019 * t - 0.057 * t**3
    if upper:
        r[:, 0] *= w / 0.533
        r[:, 2] = SPLIT + (r[:, 2] - SPLIT) * (1 - 0.070 * t - 0.166 * t**3)
    else:
        r[:, 0] *= w / 0.533
        r[:, 2] = SPLIT + (r[:, 2] - SPLIT) * (1 - 0.086 * t - 0.29 * t**3)
        v = (SPLIT - r[:, 2]) / (SPLIT - r[0, 2])
        r[:, 0] *= 1 - (0.045 * t + 0.20 * t**3) * v**2
    r[:, 1] = y
    return r


def replace(rows, section_range, ring, shell, axis, side):
    """Keep the original tessellation beyond the local chart around a hatch."""
    i, j, k, last = section_range
    r = rows[i : j + 1, k : last + 1]
    edge = np.vstack((r[0, :-1], r[:-1, -1], r[-1, :0:-1], r[:0:-1, 0]))
    patch(shell, edge, [ring], ((axis + 1) % 3, (axis + 2) % 3), side < 0)


def plating(assembly, side, upper, rows, shell):
    from surfaces import Mesh

    temp = Mesh()
    reverse = (side < 0) == upper
    grid(temp, rows, reverse)
    part = assembly.group("Airframe/CowlHardware", "nose_cowling")
    if upper:
        axis, out = (2, 1) if side == 1 else (0, -1)
        if side == 1:
            # Rounded oil access, hinge at the inboard edge and one quarter-turn latch.
            center, size, radius, box = [0.253, 1.356], [0.155, 0.172], 0.060, (2, 10, 5, 16)
        else:
            center, size, radius, box = [1.204, 0.174], [0.089, 0.149], 0.043, (0, 6, 16, 32)
        host = Cast(temp, axis)
        normal = np.eye(3)[axis] * out
        lid = part("Enamel", "OilDoor" if side == 1 else "ServiceDoor")
        contours = []
        for margin in (0, 0.0023):
            line = rounded(size[0] - 2 * margin, size[1] - 2 * margin, radius - margin, 6)
            contours.append(np.array([host.point(q + center, out) for q in line]))
        outer, inner = contours
        joint(part("DoorSeal"), outer, inner, normal)
        patch(
            lid,
            inner,
            axes=((axis + 1) % 3, (axis + 2) % 3),
            flip=out < 0,
            fill=lambda a, b: host.point((a, b), out),
            pitch=0.018,
        )
        for uv in [(0.304, 1.356)] if side == 1 else [(1.204, 0.117), (1.204, 0.231)]:
            p, n = host.seat(uv, out)
            stud(part("Fasteners"), p, n, 0.009 if side == 1 else 0.006)
        if side == 1:
            p = host.point((0.177, 1.356), 1)
            part("Brushed").bar(p - 0.047 * Y, p + 0.047 * Y, 0.0034, 8)
    elif side == 1:
        axis, out, box = 2, -1, (7, 14, 2, 9)
        host = Cast(temp, 2)
        u, v = circle(24)
        outer = np.array([host.point((0.267 + 0.068 * a, 1.596 + 0.070 * b), -1) for a, b in zip(u, v)])
        exhaust(part, outer, host)
    else:
        grid(shell, rows, reverse)
        return
    i, j, k, last = box
    for r in (rows[: i + 1], rows[j:], rows[i : j + 1, : k + 1], rows[i : j + 1, last:]):
        if min(r.shape[:2]) > 1:
            grid(shell, r, reverse)
    replace(rows, box, outer, shell, axis, out)


def exhaust(part, rim, host):
    """Flared exit, rolled nozzle and visible dark bore on the starboard side."""
    p = host.point((0.267, 1.596), -1)
    end = p + [0.062, -0.071, -0.209]
    n = unit(end - p)
    grid(part("Heat"), [rim, rim + 0.037 * Z], True, True)
    part("HardRubber").cap((rim + 0.037 * Z)[::-1])
    part("ExhaustSteel").revolve(
        end,
        n,
        [
            (-0.34, 0.037),
            (-0.125, 0.037),
            (-0.045, 0.038),
            (-0.009, 0.040),
            (-0.003, 0.042),
            (0, 0.042),
            (0, 0.039),
            (-0.01, 0.037),
            (-0.045, 0.035),
            (-0.34, 0.034),
        ],
        28,
        True,
    )
    part("HardRubber").bar(end - 0.17 * n, end - 0.16 * n, 0.035, 16)


def face_y(x, z):
    # The bowl stands proud at the hub and rolls away under the chin.
    return 2.006 - 0.076 * (x / 0.457) ** 2 - 0.07 * ((z - 0.049) / 0.39) ** 2


def inlet(part, side):
    """Wide opening with a scooped inner cheek and a nearly straight upper edge."""
    outline = [
        (0.157, 0.167),
        (0.202, 0.186),
        (0.309, 0.179),
        (0.374, 0.157),
        (0.399, 0.115),
        (0.389, 0.027),
        (0.342, -0.050),
        (0.252, -0.072),
        (0.176, -0.054),
        (0.178, 0.022),
    ]
    line = catmull_rom(outline, 4, closed=True)
    center = np.array([0.275, 0.059])
    rings = []
    for k, d in [
        (1.13, -0.006),
        (1.086, 0.002),
        (1.046, 0.001),
        (1, -0.006),
        (0.967, -0.020),
        (0.95, -0.044),
        (0.95, -0.080),
    ]:
        rings.append(
            np.array([(side * x, face_y(x, z) + d, z) for x, z in center + k * (line - center)])
        )
    grid(part("WhitePaint"), rings, side < 0, True)
    back = rings[-1].copy()
    back[:, 1] = 1.767
    grid(part("Baffle"), [rings[-1], back], side < 0, True)
    part("HardRubber").cap(back[::side])
    # Recessed lower baffle, fin pack, head bolts and pipe behind the leading lip.
    part("Baffle").box((side * 0.274, 1.819, -0.037), (0.217, 0.006, 0.102), 0.015)
    for x in np.linspace(0.216, 0.369, 17):
        part("Oxide").box((x * side, 1.807, 0.101), (0.003, 0.049, 0.17))
    for x in (0.2, 0.341):
        stud(part("Fasteners"), np.array([x * side, 1.823, -0.003]), Y, 0.004)
    part("Heat").bar([side * 0.153, 1.808, 0.153], [side * 0.371, 1.808, 0.153], 0.013)
    return rings[0]


def induction(part):
    """A recessed rectangular chin intake with an actual woven diagonal screen."""
    p = np.array([0, 1.919, -0.309])
    n = unit(Y - 0.43 * Z)
    up = np.cross(X, n)
    loops = []
    for w, h, d in [
        (0.221, 0.131, -0.020),
        (0.211, 0.125, 0.004),
        (0.202, 0.119, 0.01),
        (0.179, 0.094, 0.01),
        (0.17, 0.086, 0.005),
        (0.17, 0.086, -0.027),
    ]:
        u, v = rounded(w, h, 0.008, 3).T
        loops.append(p + d * n + np.outer(u, X) + np.outer(v, up))
    grid(part("Enamel"), loops, True, True)
    part("HardRubber").cap(loops[-1][::-1])
    for direction in (-1, 1):
        for offset in np.arange(-0.12, 0.124, 0.008):
            a, b = max(-0.044, -0.086 - offset), min(0.044, 0.086 - offset)
            line = [
                p + (offset + t) * X + t * direction * up - (0.009 + 0.00065 * direction) * n
                for t in (a, b)
            ]
            part("Baffle").bar(*line, 0.00082, 4)
    return loops[0]


def bowl(assembly):
    part = assembly.group("Airframe/NoseBowl", "nose_cowling")
    side = np.vstack((section(BOWL, False)[:-1], section(BOWL, True)[::-1]))
    start = np.vstack((side, side[-2:0:-1] * [-1, 1, 1]))
    end = start.copy()
    end[:, 0] *= 0.953
    end[:, 2] = SPLIT + (end[:, 2] - SPLIT) * 0.94
    end[:, 1] = face_y(end[:, 0], end[:, 2])
    sections = []
    for t in np.linspace(0, np.pi / 2, 7):
        row = start + (end - start) * (1 - np.cos(t))
        row[:, 1] = start[:, 1] + (end[:, 1] - start[:, 1]) * np.sin(t)
        sections.append(row)
    grid(part("WhitePaint"), sections, True, True)
    holes = [inlet(part, s) for s in (-1, 1)] + [induction(part)]
    patch(part("WhitePaint"), end, holes, (0, 2), True, lambda x, z: (x, face_y(x, z), z), 0.032)
    for s in (-1, 1):
        for x in (0.145, 0.41):
            stud(part("Fasteners"), np.array([s * x, face_y(x, 0.055), 0.055]), Y, 0.005)


def build(assembly):
    part = assembly.group("Airframe", "nose_cowling")
    seam = assembly.group("Airframe/CowlHardware", "nose_cowling")("DoorSeal")
    for side in (-1, 1):
        sign = [side, 1, 1]
        for upper in (False, True):
            shell = (
                part("WhitePaint", "NoseCowlingWhite")
                if upper
                else part("WhitePaint", "NoseCowlingStripe")
            )
            rows = np.array(
                [section(y, upper) * sign for y in np.linspace(FW + 0.003, BOWL - 0.003, 18)]
            )
            rows[:, -1, 2] += 0.0014 if upper else -0.0014
            plating(assembly, side, upper, rows, shell)
            for row, y in [(rows[0], FW), (rows[-1], BOWL)]:
                rim = section(y, upper) * sign
                n = unit((rim - [0, y, -0.16]))
                n[-1] = side * X
                flip = ((side < 0) == upper) != (y == BOWL)
                joint_open(seam, rim, row, n, flip)
                if upper:
                    # Three recessed seams meet in one tiny floor triangle.
                    floor = np.array([rim[-1], row[-1], row[-1] - 0.0028 * Z]) - 0.004 * side * X
                    seam.add(floor, [[0, 1, 2]] if flip else [[2, 1, 0]])
            if upper:
                joint_open(seam, rows[:, -1], rows[:, -1] - 0.0028 * Z, side * X, side > 0)
    bowl(assembly)


def joint_open(mesh, a, b, normal, flip):
    for start, end in [
        (a, a - 0.004 * normal),
        (a - 0.004 * normal, b - 0.004 * normal),
        (b - 0.004 * normal, b),
    ]:
        grid(mesh, [start, end], flip)


def accessories(assembly):
    """Quarter-turn screws at the seam, belly exit behind the engine and spinner."""
    from skin_mesh import pierce

    hw = assembly.group("Airframe/CowlHardware", "nose_cowling")
    top = Cast(assembly.meshes["Airframe/NoseCowlingWhite"])
    for s in (-1, 1):
        for uv in [(y, 0.066) for y in np.linspace(1.136, 1.816, 5)] + [(1.13, 0.143), (1.84, 0.125)]:
            p, n = top.seat(uv, s)
            stud(hw("Fasteners"), p, n, 0.0066)
            hw("Oxide").bar(p + 0.0015 * n, p + 0.002 * n, 0.0019, 6)
    lower = assembly.meshes["Airframe/NoseCowlingStripe"]
    keel = Cast(lower, 2)
    for s in (-1, 1):
        xy = [0.19 * s, 1.216]
        rim = np.array([keel.point(xy + q, -1) for q in rounded(0.147, 0.094, 0.012, 3)])
        pierce(lower, xy, [0.084, 0.057], 2, -1, rim)
        inner = rim + 0.05 * Z
        grid(hw("Heat"), [rim, inner], True, True)
        hw("HardRubber").cap(inner[::-1])
        lip = rim.copy()
        lip[:, 2] -= 0.002 + 0.027 * (1.263 - rim[:, 1]) / 0.094
        grid(hw("Enamel"), [rim, lip], False, True)
    spinner = assembly.group("Powerplant/PropellerHub", "propeller_spinner")
    spinner("Heat", "DriveFlange").bar(-0.062 * Y, -0.002 * Y, 0.076, 20)
    cone = spinner("WhitePaint", "Spinner")
    profile = np.array(
        [
            (-0.012, 0.132),
            (-0.007, 0.135),
            (0.012, 0.135),
            (0.056, 0.129),
            (0.115, 0.112),
            (0.178, 0.083),
            (0.245, 0.045),
            (0.292, 0.016),
            (0.307, 0.006),
            (0.311, 0.002),
        ]
    )
    cone.revolve(np.zeros(3), Y, catmull_rom(profile, 3), 40)
    spinner("DoorSeal", "Backplate").revolve(
        np.zeros(3), Y, [(-0.016, 0.124), (-0.016, 0.134), (-0.01, 0.134), (-0.01, 0.124)], 32, True
    )
    for t in np.arange(10) * np.pi / 5 + np.pi / 10:
        n = np.cos(t) * X + np.sin(t) * Z
        stud(spinner("Fasteners"), 0.135 * n + 0.008 * Y, n, 0.0042)
    prop = assembly.group("Powerplant/PropellerHub", "propeller_blades")
    for s in (-1, 1):
        blade = prop("PropBladeSatinBlack", "PropellerBlades")
        white = prop("PropTipWhite", "PropellerSafetyTips")
        rings = []
        a, b = circle(20)
        for span, chord, height in [
            (0.087, 0.074, 0.049),
            (0.134, 0.077, 0.047),
            (0.18, 0.095, 0.035),
            (0.238, 0.128, 0.029),
            (0.32, 0.145, 0.025),
            (0.44, 0.148, 0.022),
            (0.57, 0.141, 0.018),
            (0.71, 0.131, 0.017),
            (0.80, 0.124, 0.015),
            (0.855, 0.119, 0.014),
            (0.868, 0.118, 0.014),
            (0.876, 0.117, 0.013),
            (0.902, 0.11, 0.012),
            (0.926, 0.096, 0.011),
            (0.947, 0.069, 0.009),
            (0.958, 0.044, 0.007),
            (0.963, 0.025, 0.005),
            (38 * INCH, 0.005, 0.002),
        ]:
            pitch = np.arctan2(60 * INCH, 2 * np.pi * span)
            thick = Y * np.cos(pitch) - s * Z * np.sin(pitch)
            along = Y * np.sin(pitch) + s * Z * np.cos(pitch)
            rings.append(
                s * span * X
                + 0.05 * Y
                + np.outer(a * height * (1 + 0.29 * b) / 2, thick)
                + np.outer(b * chord / 2, along)
            )
        for start, end, finish in [(0, 9, blade), (9, 10, white), (10, 11, blade), (11, 17, white)]:
            finish.loft(rings[start : end + 1], caps=False)
        blade.cap(rings[0][::-1])
        white.cap(rings[-1])

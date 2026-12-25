"""Matched fixed and movable sections. All dimensions in aircraft metres."""

import numpy as np
from surfaces import X, Y, Z, unit, triangles
from stations import WING_Y, INCH
from skin_mesh import grid, stud
from airframe_hardware import static_wick, elev_hinge_y, elev_te_y, elev_z_bounds, ELEV_TE_SLOPE

SPAN = 433 * INCH
TAIL = 136 * INCH
ROOT = 64 * INCH
TIP = 44 * INCH
BREAK = 2.58
OUTER = 5.12
TIP_STATION = 5.30
HORN = 1.51
RUDDER = np.array([0, -4.86, -0.447])
ELEV = np.array([0, -4.85, -0.22])


def foil(mesh, rows, reverse=False, breaks=()):
    """Bridge opposite sides at the ends. Keep the thin trailing face flat shaded."""
    rows = np.asarray(rows)
    start = 0
    for end in (*breaks, len(rows) - 1):
        section = rows[start : end + 1]
        grid(mesh, section, reverse)
        grid(mesh, section[:, [-1, 0]], reverse)
        start = end
    if reverse:
        rows = rows[::-1]
    n = rows.shape[1]
    a = np.arange(n // 2)
    b = n - 1 - a
    f = triangles(a[:-1], b[:-1], b[1:], a[1:])
    f = np.vstack((f, [a[-1], b[-1], a[-1] + 1]))
    mesh.add(rows[0], f)
    mesh.add(rows[-1], f[:, ::-1])


def fixed(x, nose, aft, z, end, thick, lip, normal=Z):
    """Round leading edge and a cambered back blending into the hinge spar."""
    t = np.array(
        [
            0,
            0.002,
            0.009,
            0.023,
            0.047,
            0.083,
            0.136,
            0.21,
            0.30,
            0.39,
            0.48,
            0.58,
            0.68,
            0.78,
            0.87,
            0.94,
            1,
        ]
    )
    u = t * (nose - aft)
    arch = np.sqrt(t) * (1 - t) * (1 - 0.48 * t)
    half = thick * arch / 0.334 + lip * t**2
    c = z + (end - z) * t + (0.12 if normal is Z else 0) * thick * np.sin(np.pi * t)
    axis = X if normal is Z else Z
    rings = [x * axis + (nose - u[:, None]) * Y + (c + s * half)[:, None] * normal for s in (-1, 1)]
    return np.vstack((rings[0][:0:-1], rings[1]))


def ribbed(a, b, count):
    """Pressed beads run through the skin and taper into the unfolded hems."""
    yield a, 0
    for center in np.linspace(a, b, count + 2)[1:-1]:
        for delta, depth in ((-0.008, 0), (-0.003, 0.0026), (0.003, 0.0026), (0.008, 0)):
            yield center + delta, depth
    yield b, 0


def wedge(x, y, z, r, aft, trailing, bead, end=0.0014):
    """Circular hinge nose followed by thin skins, ending at a folded trailing edge."""
    t = np.array([0, 0.07, 0.33, 0.66, 0.94, 1])
    half = r * (1 - t) * (1 - 0.19 * t) + t * end + bead * np.array([0, 1, 1, 1, 1, 0])
    c = z + t * (trailing - z)
    runs = [X * x + (y + (aft - y) * t[:, None]) * Y + (c + s * half)[:, None] * Z for s in (-1, 1)]
    theta = np.arange(-3, 4) * np.pi / 8
    arc = [x * X + (y + r * np.cos(a)) * Y + (z + r * np.sin(a)) * Z for a in theta]
    return np.vstack((runs[0][::-1], arc, runs[1]))


def wing_edges(x):
    t = np.clip((x - BREAK) / (TIP_STATION - BREAK), 0, 1)
    leading = WING_Y - 0.105 * t
    return leading, leading - (ROOT + t * (TIP - ROOT))


def wing_row(x, section):
    nose, te = wing_edges(x)
    z = 0.702 + 0.018 * (x - 0.55)
    taper = np.clip((x - BREAK) / (OUTER - BREAK), 0, 1)
    if section != "Tip":
        # Common leading stations on both sides of the change of hinge line.
        end = 0.68 + 0.06 * np.clip((x - BREAK + 0.35) / 0.55, 0, 1)
        aft = -0.654 - 0.030 * taper
        width = 0.034 + 0.009 * np.clip((x - 2) / 0.58, 0, 1) - 0.029 * taper
        row = fixed(x, nose, aft, z, end, 0.106 - 0.023 * (x - 0.48) / (OUTER - 0.48), width)
        if section == "Flap":
            row[[0, -1], 1] = -0.846
            row[[0, -1], 2] = (
                0.68 + 0.036 * np.clip((x - BREAK + 0.35) / 0.35, 0, 1) + np.array([-0.034, 0.034])
            )
        return row
    # The cap wraps down around the end rib, with a rounded corner at each chord end.
    t = max(0, (x - TIP_STATION) / (SPAN / 2 - TIP_STATION))
    roll = 1 - np.sqrt(max(0, 1 - t * t))
    return fixed(
        x,
        nose - 0.107 * roll,
        te + 0.071 * roll,
        z - 0.060 * t * t,
        0.737 - 0.048 * t * t,
        0.083 * (1 - 0.91 * roll),
        0.0017,
    )


def flight_surfaces(assembly, base):
    wing = assembly.group("Airframe", "wing_structure")("WhitePaint", "HighWingTrim")
    for s, hand in ((-1, "Left"), (1, "Right")):
        panels = []
        for name, xs in (
            ("Flap", np.linspace(0.478, BREAK, 23)),
            (
                "Aileron",
                np.r_[
                    np.linspace(BREAK + 0.004, 2.895, 5),
                    np.linspace(2.95, 3.225, 6),
                    np.linspace(3.32, OUTER, 20),
                ],
            ),
            (
                "Tip",
                np.r_[
                    OUTER + 0.004,
                    5.21,
                    TIP_STATION + (SPAN / 2 - TIP_STATION) * np.sin(np.linspace(0, np.pi / 2, 10)),
                ],
            ),
        ):
            rows = np.array([wing_row(x, name) for x in xs]) * [s, 1, 1]
            panels.extend(rows)
            if name == "Tip":
                continue
            path = "ControlSurfaces/" + name + hand
            origin = np.array(
                base.GetPrimAtPath("/C172/" + path).GetAttribute("xformOp:translate").Get()
            )
            part = assembly.group(path, name.lower() + "_" + hand.lower())
            flap = name == "Flap"
            rows = []
            for x, h in ribbed(
                0.564 if flap else BREAK + 0.005,
                BREAK - 0.004 if flap else OUTER - 0.004,
                19 if flap else 32,
            ):
                t = (x - BREAK) / (OUTER - BREAK)
                y, z, r = (-0.885, 0.68, 0.033) if flap else (-0.71, 0.74, 0.042 - 0.029 * t)
                if flap:
                    z += 0.036 * np.clip((x - BREAK + 0.35) / 0.35, 0, 1)
                else:
                    z -= 0.024 * np.clip((BREAK + 0.2 - x) / 0.2, 0, 1)
                rows.append(wedge(s * x, y, z, r, wing_edges(x)[1], z - 0.017, h) - origin)
            foil(part("Enamel", "Surface"), rows, s < 0)
            for x in (0.97, 2.156) if flap else (2.82, 3.74, 4.96):
                p = s * x * X - origin + origin[2] * Z + (-0.885 if flap else -0.71) * Y
                part("Forging", "FlapHangers" if flap else "Hinges").bar(
                    p - 0.021 * X, p + 0.021 * X, 0.009, 8
                )
                if flap:
                    part("Chrome", "FlapRollers").bar(p - 0.023 * X, p + 0.023 * X, 0.005, 8)
            if not flap:
                for x, label in ((4.25, "Inner"), (4.65, "Outer")):
                    static_wick(
                        part, np.array([s * x, wing_edges(x)[1], 0.723]) - origin, "StaticWick" + label
                    )
        foil(wing, panels, s < 0)


def elevator(assembly, s, hand):
    part = assembly.group("ControlSurfaces/Elevator", "elevator")
    mesh = part("Enamel", "Surface")
    runs = [(0.213, HORN, 16, False)]
    if s > 0:
        runs = [(0.213, 0.222, 0, False), (0.226, 0.724, 6, True), (0.728, HORN, 10, False)]
    rows = []
    for left, right, count, trim in runs:
        for x, h in ribbed(left, right, count):
            y = elev_hinge_y(x) + 0.005 if trim else elev_te_y(x)
            rows.append(
                wedge(s * x, 0, 0, 0.032, y, 0.009 if trim else 0.0125, h, 0.009 if trim else 0.0015)
            )
    foil(mesh, rows, s < 0, (1, 2, 27, 28) if s > 0 else ())
    # Extended tip ahead of the hinge axis. Its inboard face clears the stabilizer.
    tip = []
    for t in np.linspace(0, np.pi / 2, 13):
        x = HORN + 0.004 + (TAIL / 2 - HORN - 0.004) * np.sin(t)
        k = 1 - np.cos(t)
        tip.append(
            fixed(
                s * x,
                0.259 - 0.111 * k,
                elev_te_y(x) + 0.073 * k,
                0.004,
                0.0125,
                0.036 * (1 - 0.88 * k),
                0.0017,
            )
        )
    foil(part("WhitePaint", "BalanceHorn"), tip, s < 0)
    for x in (1.555, 1.64):
        stud(part("Fasteners", "BalanceBolts"), np.array([s * x, 0.060, 0.036]), Z, 0.0045)
    static_wick(part, np.array([s * 1.30, elev_te_y(1.30), 0.0125]), "StaticWick" + hand)


def trim_tab(assembly):
    # Retain the original 0.5 m trim installation and its exact local axis.
    mid = 0.475
    y = elev_hinge_y(mid)
    z = np.mean(elev_z_bounds(mid, y))
    pivot = np.array([mid, y, z])
    axis = unit(X + ELEV_TE_SLOPE * Y)
    tab = assembly.group(
        "ControlSurfaces/Elevator/TrimTab", "elevator", [("trim_elevator", pivot, axis, -1.0, False)]
    )
    rings = [
        wedge(x, elev_hinge_y(x) - 0.006, z, 0.006, elev_te_y(x), 0.0125, h)
        for x, h in ribbed(0.229, 0.721, 6)
    ]
    foil(tab("Enamel", "Surface"), rings)
    tab("Brushed", "Hinge").bar(pivot - 0.244 * axis, pivot + 0.244 * axis, 0.004, 10)
    for name, d, r in (("HornBase", 0.006, 0.009), ("Horn", 0.026, 0.005)):
        p = np.array([0.36, elev_hinge_y(0.36) - 0.037, z])
        tab("Forging", name).bar(p, p - d * Z, r, 8)
    tab("Chrome", "ClevisPin").bar(p - 0.026 * Z - 0.009 * X, p - 0.026 * Z + 0.009 * X, 0.002, 8)
    part = assembly.group("ControlSurfaces/Elevator", "elevator")
    part("Chrome", "TrimPushrod").bar(p - 0.026 * Z, p - 0.029 * Z + 0.159 * Y, 0.003, 8)
    part("WhitePaint", "TrimActuatorShroud").box(
        p + 0.145 * Y - 0.021 * Z, (0.033, 0.107, 0.036), 0.013, 3
    )


def horizontal_tail(assembly):
    stab = assembly.group("Airframe", "cabin_exterior")("WhitePaint", "Stabilizer")
    for s, hand in ((-1, "Left"), (1, "Right")):
        rows = []
        for x in np.linspace(0.074, HORN - 0.034, 19):
            rows.append(
                fixed(s * x, 0.775 - 0.197 * x, 0.038, 0.005, 0, 0.059 - 0.014 * x, 0.034) + ELEV
            )
        # Rounded leading portion of the tip, separated from the elevator horn.
        for t in np.linspace(0, np.pi / 2, 10):
            x = HORN - 0.001 + (TAIL / 2 - HORN + 0.001) * np.sin(t)
            k = 1 - np.cos(t)
            rows.append(
                fixed(
                    s * x,
                    0.478 - 0.115 * k,
                    0.274 + 0.027 * k,
                    0.005,
                    0.004,
                    0.038 * (1 - 0.86 * k),
                    0.026 * (1 - 0.86 * k),
                )
                + ELEV
            )
        foil(stab, rows, s < 0, (18, 19))
        elevator(assembly, s, hand)
    trim_tab(assembly)


def hinge(z):
    return -4.86 - (z + 0.447) * 0.261309 / 0.965255


def fin_aft(z):
    return hinge(z) + np.interp(z, [0.99, 1.19, 1.25, 1.43], [0.041, 0.039, -0.078, -0.089])


def rudder_te(z):
    return -5.416 - 0.29198 * (z + 0.447)


def vertical_tail(assembly):
    fixed_part = assembly.group("Airframe", "cabin_exterior")
    fin = fixed_part("WhitePaint", "Fin")
    rows = []
    # Fixed dorsal fillet sweeps into the steep fin leading edge.
    for z in np.r_[
        -0.447,
        -0.401,
        -0.34,
        -0.29,
        np.linspace(-0.214, 0.085, 6),
        0.12,
        0.16,
        0.20,
        0.24,
        0.30,
        np.linspace(0.36, 1.19, 15),
        1.25,
        1.29,
        1.34,
        1.37,
        1.39,
        1.401,
        1.406,
    ]:
        y = np.interp(
            z,
            [
                -0.447,
                -0.214,
                -0.06,
                0.02,
                0.085,
                0.12,
                0.16,
                0.20,
                0.24,
                0.30,
                1.29,
                1.34,
                1.37,
                1.39,
                1.401,
                1.406,
            ],
            [
                -4.68,
                -4.20,
                -3.72,
                -3.22,
                -2.96,
                -3.36,
                -3.66,
                -3.83,
                -3.94,
                -4.04,
                -5.025,
                -5.076,
                -5.114,
                -5.149,
                -5.18,
                -5.225,
            ],
        )
        width = np.interp(
            z, [-0.214, 0.085, 0.16, 0.3, 1.35, 1.406], [0.088, 0.052, 0.044, 0.065, 0.042, 0.032]
        )
        rows.append(fixed(z, y, fin_aft(z), 0, 0, width, 0.032, -X))
    foil(fin, rows)
    part = assembly.group("ControlSurfaces/Rudder", "rudder")
    rows = []
    for z in np.r_[
        -0.447, -0.432, -0.413, -0.35, np.linspace(-0.3, 1.19, 23), 1.25, 1.29, 1.34, 1.36, 1.372
    ]:
        # Offset the top hinge cut aft of the NAV boots, including rudder travel.
        y = fin_aft(z) - (0.013 if z < 1.19 else 0.037)
        te = rudder_te(z) + np.interp(z, [-0.447, -0.412, 1.34, 1.372], [0.224, 0, 0, 0.022])
        if z == 1.34:
            te = 2.34364 - 326 * INCH
        yz = wedge(0, y - 0.032, 0, 0.032, te, 0, 0, 0.00165)
        rows.append(np.column_stack((-yz[:, 2], yz[:, 1], np.full(len(yz), z))) - RUDDER)
    foil(part("Enamel", "Surface"), rows)
    p = np.array([0, rudder_te(0.025), 0.025]) - RUDDER
    part("Enamel", "GroundTrimTab").box(p + [0, -0.025, 0], (0.003, 0.082, 0.181))
    part("Brushed", "GroundTrimFlange").bar(p - 0.08 * Z, p + 0.08 * Z, 0.004, 8)
    for dz in (-0.063, 0, 0.063):
        stud(part("Fasteners", "GroundTrimRivets"), p + dz * Z - 0.003 * X, -X, 0.003)
    static_wick(part, np.array([0, rudder_te(0.77), 0.77]) - RUDDER, "StaticWick")
    lamp = np.array([0, rudder_te(1.312) + 0.009, 1.312]) - RUDDER
    part("WhitePaint", "TailLightShroud").bar(lamp + 0.057 * Y, lamp, 0.019, 16, 0.014)
    part("Chrome", "TailLightReflector").bar(lamp, lamp - 0.004 * Y, 0.013, 16)
    part("LensClear", "TailLight").revolve(
        lamp, -Y, [(0.003, 0.013), (0.009, 0.012), (0.015, 0.006)], 16
    )


def build(assembly, base):
    flight_surfaces(assembly, base)
    horizontal_tail(assembly)
    vertical_tail(assembly)

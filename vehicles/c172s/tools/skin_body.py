"""Cabin sheets cut to the seven existing panes, sill, belly and tapered tail cone."""

import numpy as np
from pxr import UsdGeom
from stations import FIREWALL_Y as FW
from surfaces import X, Y, Z, rounded, unit
from skin_mesh import chain, grid, joint, patch

AFT = -1.86
# Right side, from the keel to the cheek joint. The floor remains inside the sill radius.
KEEL = np.array(
    [
        (0, -0.766),
        (0.08, -0.765),
        (0.16, -0.761),
        (0.24, -0.754),
        (0.32, -0.742),
        (0.38, -0.726),
        (0.425, -0.708),
        (0.457, -0.688),
        (0.485, -0.662),
        (0.505, -0.632),
        (0.52, -0.59),
        (0.528, -0.547),
    ]
)
SIDE_Z = np.linspace(-0.547, 0.05, 13)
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
        (0.305, 0.621, 0.535),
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
    )


def bottom(y):
    r = KEEL.copy()
    r[:, 0] *= width(y, -0.547) / 0.528
    r[:, 1] += np.interp(y, [AFT, -0.7, 0.6, FW], [0.074, 0, 0.003, 0.04]) * (
        (0.528 - KEEL[:, 0]) / 0.528
    )
    return np.insert(r, 1, y, axis=1)


def firewall():
    return np.vstack((bottom(FW)[:-1], [(width(FW, z), FW, z) for z in SIDE_Z]))


def crown():
    t = np.linspace(0, np.pi / 2, 33)
    return np.stack((width(FW, 0.05) * np.sin(t), t * 0 + FW, 0.05 + 0.294 * np.cos(t) ** 0.67), 1)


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


def doors(side, panes, panels, seals):
    # CCW in YZ, clipped corners alongside the inclined A post and lower longeron.
    opening = chain(
        [
            (0.391, -0.412),
            (0.366, 0.064),
            (0.337, 0.155),
            (0.21, 0.487),
            (0.171, 0.549),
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
            (0.305, -0.501),
            (0.339, -0.496),
            (0.369, -0.481),
            (0.385, -0.454),
        ],
        0.05,
        True,
    )
    holes = [panes[side, "rear"]]
    for kind in ("door", "baggage"):
        if kind == "baggage":
            if side == 1:
                continue
            opening = chain(rounded(0.443, 0.479, 0.049, 5) + [-1.503, -0.267], 0.046, True)
        outer = outline(opening, side)
        inner = outline(opening, side, 0.0036)
        holes.append(outer)
        joint(seals, outer, inner, side * X, 0.006)
        glass = [panes[side, "door"]] if kind == "door" else []
        patch(panels, inner, glass, (1, 2), side < 0, lambda y, z: (side * width(y, z), y, z))
    return holes


def cabin(assembly, base):
    glass = panes(base)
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
        sill = e[(e[:, 0] * side >= -1e-6) & (e[:, 1] > 0.395) & (e[:, 2] < 0.36)]
        sill = sill[np.argsort(sill[:, 0] * side)]
        post = e[(e[:, 0] * side > 0.531) & (e[:, 1] <= 0.41 + 1e-5)]
        post = post[np.argsort(post[:, 2])]
        sill = sill[:33]
        assert len(sill) == 33 and len(post) == 13
        # Terminate the metal inside the gasket. The apron ends at the firewall cheek.
        rows = np.linspace(sill, crown() * sign, 8)
        grid(apron, rows, side < 0)
        floor = np.array([bottom(y)[-1] for y in FLOOR_Y]) * sign
        rail = np.vstack((RAIL, REAR[1:]))[:, [2, 0, 1]] * sign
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
        holes = doors(side, glass, panels, seals)
        # A narrow formed shoulder behind the screen covers the inside post trim.
        shoulder = [(side * 0.540, y - 0.024, z) for _, y, z in post[:-1]]
        patch(
            wall, rim, holes, (1, 2), side < 0, lambda y, z: (side * width(y, z), y, z), 0.054, shoulder
        )
        grid(lower, [bottom(y) * sign for y in FLOOR_Y], side > 0)
        aft_roof(roof, side, glass, e, sign)


def aft_roof(mesh, side, glass, screen, sign):
    head = screen[(screen[:, 0] * side >= -1e-6) & (screen[:, 2] > 0.61) & (screen[:, 1] > 0.32)]
    head = head[np.argsort(head[:, 0] * side)][:33]
    assert len(head) == 33
    edge = REAR[:, [2, 0, 1]] * sign
    rows = []
    for i, (y, z, w) in enumerate(RAIL):
        peak = np.interp(
            y,
            [-1.32, -1.12, -0.92, -0.7, -0.4, -0.15, 0.1, 0.26, 0.327],
            [0.505, 0.61, 0.675, 0.724, 0.769, 0.796, 0.811, 0.802, 0.797],
        )
        x = np.linspace(0, 1, 15)
        # Flatten the header above the outer bends of the installed headliner.
        roll = np.clip((y + 0.04) / 0.24, 0, 1)
        arc = 0.35 * x**2 + 0.65 * x**10
        h = peak - (peak - z) * ((1 - roll) * arc + roll * (0.12 * x**2 + 0.88 * x**13))
        rows.append(np.stack((side * x * w, x * 0 + y, h), 1))
    # Header to cabin. Use a chart to join unequal edge counts.
    patch(mesh, np.vstack((head, rows[0][::-1])), axes=(0, 1))
    grid(mesh, rows, side > 0)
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


def cone(assembly):
    """Taper both longerons, rounding the keel into a narrow empennage saddle."""
    mesh = assembly.group("Airframe", "cabin_exterior")("WhitePaint", "TailCone")
    section = tail_section()
    rows = []
    for y in np.linspace(AFT, -4.808, 43):
        t = (AFT - y) / (AFT + 4.808)
        p = section.copy()
        p[:, 1] = y
        p[:, 0] *= 1 - 0.77 * t
        p[:, 2] = (section[:, 2] + 0.23) * (1 - 0.48 * t) - 0.23
        # Taper the crown a little faster where it enters the dorsal fillet.
        p[:, 2] -= 0.045 * t * np.clip((section[:, 2] + 0.48) / 0.6, 0, 1)
        rows.append(np.vstack((p, p[-2:0:-1] * [-1, 1, 1])))
    mesh.loft(rows, caps=False)
    mesh.cap(rows[-1])

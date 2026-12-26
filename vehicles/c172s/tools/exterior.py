"""Skin-fitted closure lines and hardware. Coordinates are in the generic model frame."""

import numpy as np
from cowling import round_shoulders
from pxr import UsdGeom
from surfaces import X, Y, Z, circle, rounded, unit


class Skin:
    """Project onto actual triangles along a coordinate axis, with the outer hit foremost."""

    def __init__(self, base, names, axis):
        self.axis = axis
        self.pair = [(axis + 1) % 3, (axis + 2) % 3]
        parts = []
        for name in names:
            path = name if name.startswith("/") else "/C172/Airframe/" + name
            g = UsdGeom.Mesh(base.GetPrimAtPath(path))
            points = np.array(g.GetPointsAttr().Get(), dtype=float)
            faces = np.array(g.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
            parts.append(points[faces])
        raw = np.vstack(parts)
        basis = (raw[:, 1:] - raw[:, 0:1])[:, :, self.pair]
        keep = np.abs(np.linalg.det(basis)) > 1e-9
        self.inverse = np.linalg.inv(basis[keep])
        self.tri = raw[keep]
        self.origin = self.tri[:, 0, self.pair]

    def point(self, coords, side, offset=0):
        bary = np.einsum("ni,nij->nj", coords - self.origin, self.inverse)
        hits = ((bary >= -1e-6).all(axis=1)) & (bary.sum(axis=1) <= 1.000001)
        if not hits.any():
            raise ValueError(f"no skin under {coords} on side {side}")
        verts = self.tri[hits, :, self.axis]
        heights = verts[:, 0] + ((verts[:, 1:] - verts[:, 0:1]) * bary[hits]).sum(axis=1)
        p = np.empty(3)
        p[self.pair] = coords
        p[self.axis] = side * ((side * heights).max() + offset)
        return p

    def trace(self, mesh, path, side, width, offset, closed=False):
        """A sheet-width seam with both margins fitted to the skin."""
        points = np.asarray(path)
        a, b = (points, np.roll(points, -1, axis=0)) if closed else (points[:-1], points[1:])
        line = []
        for first, last in zip(a, b):
            n = int(np.ceil(np.linalg.norm(last - first) / 0.025))
            line.extend(np.linspace(first, last, n, endpoint=False))
        if not closed:
            line.append(points[-1])
        line = np.array(line)
        tangent = np.roll(line, -1, axis=0) - np.roll(line, 1, axis=0)
        if not closed:
            tangent[0], tangent[-1] = line[1] - line[0], line[-1] - line[-2]
        across = unit(tangent)[:, ::-1] * [1, -1] * (side * width / 2)
        vertices = [
            self.point(pt, side, offset)
            for pair in zip(line - across, line + across)
            for pt in pair
        ]
        count = len(vertices)
        faces = []
        for i in range(0, count if closed else count - 2, 2):
            j = (i + 2) % count
            faces.extend([(i, i + 1, j), (i + 1, j + 1, j)])
        mesh.add(round_shoulders(np.array(vertices)), faces)


def build(assembly, base):
    shell = Skin(base, ["CabinWhite", "CabinStripe", "NoseCowlingWhite", "NoseCowlingStripe"], 0)
    cowl_top = Skin(base, ["NoseCowlingWhite", "NoseCowlingStripe"], 2)
    belly = Skin(base, ["GearStruts", "CabinWhite", "CabinTrim"], 2)
    outer = assembly.group("Airframe/Doors", "cabin_exterior")
    ext_hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    for side in (-1, 1):
        normal = side * X
        # Thin joint around the door up to the exposed border of the high wing.
        door = [
            (0.192, 0.499),
            (0.327, 0.166),
            (0.370, 0.065),
            (0.403, -0.427),
            (0.398, -0.463),
            (0.374, -0.487),
            (0.321, -0.501),
            (-0.510, -0.501),
            (-0.570, -0.477),
            (-0.599, -0.438),
            (-0.612, -0.392),
            (-0.612, 0.434),
        ]
        shell.trace(outer("DoorSeal"), door, side, 0.0046, 0.005)
        # Keep /Doors/Brushed strictly for the cabin door handle (reference.rs lever check).
        p = shell.point((-0.386, 0.034), side, 0.007)
        outer("DoorSeal").box(p, (0.011, 0.128, 0.030), 0.005, 3, bevel=0.002)
        outer("Brushed").box(p + 0.007 * normal, (0.009, 0.107, 0.016), 0.004, 3, bevel=0.0025)
        outer("Brushed").bar(p + 0.039 * Y, p + 0.039 * Y + 0.015 * normal, 0.014, 16)
        lock = shell.point((-0.293, 0.034), side, 0.001)
        outer("Fasteners").bar(lock, lock + 0.006 * normal, 0.009, 16)
        outer("Oxide").bar(lock + 0.006 * normal, lock + 0.0072 * normal, 0.0038, 10)
        outer("HardRubber").box(lock + 0.0074 * normal, (0.001, 0.0014, 0.0065), 0.0003)
        # Multi-knuckle cabin door hinges with strap plates and chrome hinge pins.
        for z in (0.045, -0.416):
            hinge = shell.point((0.378 if z > 0 else 0.400, z), side, 0.003)
            outer("WhitePaint").box(hinge - 0.002 * normal, (0.008, 0.034, 0.044), 0.003, 2)
            outer("WhitePaint").bar(hinge - 0.031 * Z, hinge + 0.031 * Z, 0.011, 14)
            outer("Chrome").bar(hinge - 0.033 * Z, hinge + 0.033 * Z, 0.0042, 10)
            for dz in (-0.012, 0.012):
                outer("Fasteners").bar(hinge + (dz - 0.002) * Z, hinge + (dz + 0.002) * Z, 0.0115, 12)
        # Cabin boarding step emerging cleanly from under the lower fuselage sill.
        sill_edge = shell.point((0.120, -0.540), side, 0.0)
        step_root = sill_edge - side * 0.065 * X - 0.065 * Z
        step_bend = sill_edge + side * 0.068 * X - 0.145 * Z
        step_tip = step_bend + side * 0.085 * X
        ext_hw("WhitePaint").sweep([step_root, step_bend, step_tip], 0.0105, Y, 14)
        pad_c = 0.5 * (step_bend + step_tip) + 0.008 * Z
        ext_hw("HardRubber").box(pad_c, (0.088, 0.044, 0.008), 0.003, 2, bevel=0.0015)
        for dy in (-0.014, 0.0, 0.014):
            ext_hw("Charcoal").box(pad_c + dy * Y + 0.005 * Z, (0.078, 0.004, 0.0022), 0.0005)
        # Upper/lower cowl split and the stepped firewall joint with slotted Camloc fasteners.
        cowl = assembly.group("Airframe/CowlHardware", "nose_cowling")
        split = [(0.971, 0.069), (1.42, 0.074), (1.72, 0.081), (1.75, 0.082)]
        shell.trace(cowl("Seam"), split, side, 0.004, 0.0025)
        shell.trace(
            cowl("Seam"),
            [(0.962, 0.212), (0.972, 0.057), (1.065, -0.106), (1.082, -0.487)],
            side,
            0.005,
            0.005,
        )
        for y, z in (
            (1.01, 0.069),
            (1.115, 0.070),
            (1.221, 0.071),
            (1.330, 0.073),
            (1.437, 0.075),
            (1.540, 0.0765),
            (1.64, 0.078),
            (0.977, 0.140),
            (1.025, -0.025),
            (1.087, -0.198),
            (1.091, -0.414),
        ):
            p = round_shoulders(shell.point((y, z), side, 0.003)[None, :])[0]
            cowl("DoorSeal").bar(p - 0.004 * normal, p + 0.0035 * normal, 0.0082, 12)
            cowl("Fasteners").bar(p + 0.002 * normal, p + 0.0048 * normal, 0.0068, 12)
            cowl("HardRubber").box(p + 0.0050 * normal, (0.0012, 0.0085, 0.0016), 0.0003)

    # Starboard upper cowling oil-dipstick access door (IPC 71-10-00):
    # bevelled flush lid, dark shadow recess, inboard piano hinge barrel & recessed push-button latch.
    cowl_hw = assembly.group("Airframe/CowlHardware", "nose_cowling")
    od_cx, od_cy = 0.292, 1.365
    od_w, od_h, od_r = 0.146, 0.144, 0.016
    oil_loop = rounded(od_w, od_h, od_r, 5) + [od_cx, od_cy]
    cowl_top.trace(cowl_hw("DoorSeal"), oil_loop, 1, 0.0046, 0.0016, True)
    # Bevelled flush painted door lid tessellated cleanly onto the rounded starboard cowling.
    lid_outer = rounded(od_w - 0.004, od_h - 0.004, od_r - 0.002, 5) + [od_cx, od_cy]
    lid_inner = rounded(od_w - 0.011, od_h - 0.011, od_r - 0.005, 5) + [od_cx, od_cy]
    p_outer = round_shoulders(np.array([cowl_top.point(pt, 1, 0.0014) for pt in lid_outer]))
    p_inner = round_shoulders(np.array([cowl_top.point(pt, 1, 0.0032) for pt in lid_inner]))
    p_center = round_shoulders(cowl_top.point((od_cx, od_cy), 1, 0.0034)[None, :])[0]
    n_od = len(p_outer)
    idx_od = np.arange(n_od)
    nxt_od = (idx_od + 1) % n_od
    # Bevel skirt (outer->inner) + domed top fan (inner->center), outward normal (+Z/+X).
    bevel_faces = np.vstack(
        (
            np.column_stack((idx_od, nxt_od, n_od + nxt_od)),
            np.column_stack((idx_od, n_od + nxt_od, n_od + idx_od)),
            np.column_stack((n_od + idx_od, n_od + nxt_od, np.full(n_od, 2 * n_od))),
        )
    )
    cowl_hw("WhitePaint").add(np.vstack((p_outer, p_inner, p_center[None, :])), bevel_faces)
    # Inboard piano hinge knuckle barrel (alternating painted/brushed knuckles + chrome hinge pin).
    hinge_x = od_cx - 0.5 * od_w + 0.002
    hinge_ys = np.linspace(od_cy - 0.056, od_cy + 0.056, 8)
    h_pts = round_shoulders(np.array([cowl_top.point((hinge_x, hy), 1, 0.0032) for hy in hinge_ys]))
    for i in range(len(h_pts) - 1):
        mat = "WhitePaint" if i % 2 == 0 else "Brushed"
        cowl_hw(mat).bar(h_pts[i], h_pts[i + 1], 0.0028, 10)
    cowl_hw("Chrome").bar(h_pts[0] - 0.003 * Y, h_pts[-1] + 0.003 * Y, 0.0016, 8)
    # Outboard recessed KM610 push-button / turn-lock latch pocket.
    lx, ly = od_cx + 0.048, od_cy
    oil_latch = round_shoulders(cowl_top.point((lx, ly), 1, 0.0030)[None, :])[0]
    lp_x = round_shoulders(cowl_top.point((lx + 0.015, ly), 1, 0.0030)[None, :])[0]
    lp_y = round_shoulders(cowl_top.point((lx, ly + 0.015), 1, 0.0030)[None, :])[0]
    l_tx = unit(lp_x - oil_latch)
    l_ty = unit(lp_y - oil_latch)
    l_n = unit(np.cross(l_tx, l_ty))
    l_ty = np.cross(l_n, l_tx)
    cowl_hw("Brushed").box(
        oil_latch + 0.0005 * l_n, (0.022, 0.032, 0.0032), 0.006, 3, (l_tx, l_ty, l_n), bevel=0.0008
    )
    cowl_hw("DoorSeal").box(
        oil_latch + 0.0015 * l_n, (0.016, 0.024, 0.0022), 0.004, 2, (l_tx, l_ty, l_n)
    )
    cowl_hw("Chrome").bar(oil_latch + 0.0010 * l_n, oil_latch + 0.0030 * l_n, 0.0062, 16)
    cowl_hw("HardRubber").box(
        oil_latch + 0.0032 * l_n, (0.0085, 0.0018, 0.0009), 0.0003, 1, (l_tx, l_ty, l_n)
    )

    # 3 nose-belly fuel quick-drain valves (gascolator/strainer, fuel reservoir, fuel selector)
    # completing the 13-point C172S fuel sump system (+10 wing sumps in wings.py).
    belly_full = Skin(base, ["GearStruts", "CabinWhite", "CabinTrim", "NoseCowlingWhite"], 2)
    for dx, dy in ((-0.075, 0.98), (-0.065, 0.56), (0.00, 0.32)):
        dp = belly_full.point((dx, dy), -1)
        ext_hw("DoorSeal").bar(dp + 0.003 * Z, dp - 0.0014 * Z, 0.012, 18)
        ext_hw("Brushed").bar(dp + 0.002 * Z, dp - 0.0025 * Z, 0.009, 16)
        ext_hw("Brass").revolve(
            dp,
            -Z,
            [(0.0015, 0.0065), (0.0048, 0.0065), (0.0062, 0.0050), (0.0070, 0.0044)],
            6,
        )
        ext_hw("Chrome").bar(dp - 0.0060 * Z, dp - 0.0125 * Z, 0.0017, 10)
        ext_hw("HardRubber").bar(dp - 0.0120 * Z, dp - 0.0130 * Z, 0.0009, 8)

    # Port forward fuselage static pressure port button.
    sp = shell.point((0.82, -0.12), -1, 0.0015)
    ext_hw("Brushed").bar(sp + 0.002 * X, sp - 0.0025 * X, 0.011, 20)
    ext_hw("HardRubber").bar(sp - 0.0022 * X, sp - 0.0030 * X, 0.0024, 12)

    # Aft belly tail tie-down eye ring with bolted forged mounting flange.
    td = belly.point((0.0, -4.45), -1)
    ext_hw("Forging").box(td - 0.002 * Z, (0.036, 0.056, 0.007), 0.008, 2)
    for dy in (-0.018, 0.018):
        ext_hw("Fasteners").bar(td + dy * Y + 0.002 * Z, td + dy * Y - 0.007 * Z, 0.0032, 6)
    ext_hw("Forging").bar(td + 0.004 * Z, td - 0.015 * Z, 0.013, 16)
    a, b = circle(20)
    ring = td - 0.038 * Z + 0.024 * (np.outer(a, Y) + np.outer(b, Z))
    ext_hw("Brushed").sweep(ring, 0.0055, X, 10, True)

    # Only the port wall has the rear baggage door (flush latch, lock & dual aft hinges).
    door = rounded(0.443, 0.477, 0.049, 5) + [-1.503, -0.270]
    shell.trace(outer("DoorSeal"), door, -1, 0.004, 0.005, True)
    bh = shell.point((-1.658, -0.335), -1, 0.004)
    ext_hw("DoorSeal").box(bh, (0.009, 0.078, 0.026), 0.004, 2)
    ext_hw("Chrome").box(bh - 0.004 * X, (0.006, 0.062, 0.014), 0.003, 2, bevel=0.0015)
    for y in (-1.636, -1.681):
        p = shell.point((y, -0.335), -1, 0.004)
        outer("Brushed").bar(p + X * 0.009, p - 0.003 * X, 0.011, 12)
        outer("Oxide").bar(p - 0.003 * X, p - 0.005 * X, 0.005, 10)
    for hz in (-0.12, -0.40):
        hp = shell.point((-1.292, hz), -1, 0.003)
        ext_hw("WhitePaint").bar(hp - 0.024 * Z, hp + 0.024 * Z, 0.0075, 10)
        ext_hw("Chrome").bar(hp - 0.026 * Z, hp + 0.026 * Z, 0.0032, 8)


def grab_handle(part, side, a, b):
    """Build the raised bow from its two foot centres on the final cowling."""
    normal = unit(side * 0.62 * X + Z)
    delta = b - a
    for foot in [a, b]:
        axis = unit(np.cross(normal,delta))
        part("WhitePaint").revolve(foot, normal, [
            (-.005,.011),(.0014,.011),(.0026,.0098),(.0032,.0068)],16)
        for sign in (-1,1):
            screw = foot+.00235*normal+sign*.0081*axis
            part("Brushed","GripScrews").bar(screw-.001*normal,screw+.0004*normal,.00145,8)
    curve = [
        a + t * delta + h * normal
        for t, h in [
            (0, -0.003),
            (0, 0.011),
            (0.025, 0.017),
            (0.078, 0.024),
            (0.15, 0.025),
            (0.85, 0.025),
            (0.922, 0.024),
            (0.975, 0.017),
            (1, 0.011),
            (1, -0.003),
        ]
    ]
    part("WhitePaint").sweep(curve, [.00565]*3 + [.005]*4 + [.00565]*3,X,14)
    # Worn black top of the grip under the port window in 0462.
    if side < 0:
        part("DryRubber","HandleWrap").sweep(curve[3:7], [.0057,.00594,.00594,.0057],X,14)

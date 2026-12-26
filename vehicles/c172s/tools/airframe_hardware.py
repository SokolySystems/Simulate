"""Sculpted wing lights, stall inlet, heated pitot, static wicks, tail light and articulated trim tab."""

import numpy as np
from exterior import Skin
from pxr import UsdGeom
from surfaces import Mesh, X, Y, Z, catmull_rom, circle, rounded, triangles, unit

# Starboard elevator trailing edge slope from c172.usdc:
# (0.2109, -0.5576, 0.0125) -> (1.4799, -0.3850, 0.0125).
ELEV_TE_SLOPE = (-0.3850 - (-0.5576)) / (1.4799 - 0.2109)
TAB_X0 = 0.225
TAB_X1 = 0.725
TAB_CHORD = 0.112
TAB_GAP = 0.0025


def elev_te_y(x):
    return -0.5576 + ELEV_TE_SLOPE * (x - 0.2109)


def elev_hinge_y(x):
    return elev_te_y(x) + TAB_CHORD


def wingtip_lights(assembly, base):
    """Sculpted Whelen aerodynamic wingtip nav/strobe housings, reflectors and lenses."""
    wing_x = Skin(base, ["HighWingTrim"], 0)
    housing = assembly.group("Airframe/WingLights", "wing_hardware")
    for side, hand, nav_mat, nav_x in (
        (-1, "Left", "NavRed", -5.44),
        (1, "Right", "NavGreen", 5.40),
    ):
        # Preserve /C172/Airframe/NavLightRight exact centroid (5.40, 0.27, 0.80) for reference.rs.
        nav_c = np.array([nav_x, 0.270, 0.800])
        strobe_c = np.array([nav_x, 0.200, 0.800])
        tip_in = wing_x.point((0.235, 0.800), side)[0] - side * 0.012
        # Painted white aerodynamic teardrop wingtip light fairing bridging nav + strobe bays
        # (real C172S fiberglass tips are painted white; only the recessed lens bezels are dark/chrome).
        pod_loops = []
        for dy, w_out, h_z in (
            (0.062, 0.007, 0.013),
            (0.048, 0.018, 0.021),
            (0.026, 0.025, 0.025),
            (-0.010, 0.027, 0.026),
            (-0.054, 0.025, 0.024),
            (-0.088, 0.018, 0.020),
            (-0.115, 0.008, 0.012),
        ):
            sec = rounded(w_out, h_z * 2.0, min(w_out, h_z) * 0.45, 4)
            cx = tip_in + side * (w_out * 0.5)
            ring = np.array([cx, 0.235 + dy, 0.800]) + np.outer(sec[:, 0], side * X) + np.outer(sec[:, 1], Z)
            if side < 0:
                ring = ring[::-1]
            pod_loops.append(ring)
        housing("WhitePaint").loft(pod_loops)
        # Bezel retaining screws on top & bottom of the wingtip light pod.
        for sy in (0.285, 0.175):
            for sz in (-0.022, 0.022):
                p = np.array([nav_x - side * 0.006, sy, 0.800 + sz])
                housing("Fasteners").bar(p - 0.003 * Z * np.sign(sz), p + 0.002 * Z * np.sign(sz), 0.0022, 8)
        # Parabolic chrome reflector cup behind nav lens & strobe flash tube.
        nav_axis = unit(side * 0.72 * X + 0.69 * Y)
        housing("Chrome").revolve(
            nav_c - 0.008 * nav_axis,
            nav_axis,
            [(0.0, 0.004), (0.004, 0.012), (0.010, 0.016), (0.012, 0.017)],
            20,
        )
        # Sculpted red/green navigation lens keeping /C172/Airframe/NavLight{Left,Right} path.
        nav_lens = assembly.group("Airframe", "cabin_exterior")(nav_mat, "NavLight" + hand)
        nav_lens.revolve(
            nav_c - 0.014 * nav_axis,
            nav_axis,
            [
                (0.0, 0.0155),
                (0.009, 0.0185),
                (0.018, 0.0190),
                (0.025, 0.0155),
                (0.029, 0.0090),
                (0.031, 0.0025),
            ],
            24,
        )
        # Aft strobe quartz flash cup + domed clear acrylic lens (beacon_light).
        stb_axis = unit(side * 0.94 * X - 0.34 * Y)
        housing("Chrome").revolve(
            strobe_c - 0.006 * stb_axis,
            stb_axis,
            [(0.0, 0.004), (0.004, 0.011), (0.009, 0.015)],
            20,
        )
        strobe = assembly.group("Airframe", "beacon_light")("LensClear", "Strobe" + hand)
        strobe.revolve(
            strobe_c - 0.012 * stb_axis,
            stb_axis,
            [
                (0.0, 0.0145),
                (0.008, 0.0170),
                (0.016, 0.0168),
                (0.022, 0.0135),
                (0.026, 0.0075),
                (0.0275, 0.0022),
            ],
            24,
        )


def _clip_polygon_vn(poly, fn):
    """Sutherland-Hodgman clip of a 6D (pos, normal) polygon keeping vertices with fn(v) >= 0."""
    if len(poly) < 3:
        return []
    out = []
    n = len(poly)
    for i in range(n):
        a = poly[i]
        b = poly[(i + 1) % n]
        fa, fb = fn(a), fn(b)
        if fa >= 0.0:
            out.append(a)
            if fb < 0.0:
                t = fa / (fa - fb)
                out.append(a + t * (b - a))
        elif fb >= 0.0:
            t = fa / (fa - fb)
            out.append(a + t * (b - a))
    return out


def _fan_polygon_vn(poly, mesh):
    """Triangulate a convex 6D (pos, normal) polygon while preserving smooth vertex normals."""
    if len(poly) < 3:
        return
    arr = np.asarray(poly, dtype=float)
    keep = [0]
    for i in range(1, len(arr)):
        if np.linalg.norm(arr[i, :3] - arr[keep[-1], :3]) > 1e-6:
            keep.append(i)
    if len(keep) > 1 and np.linalg.norm(arr[keep[0], :3] - arr[keep[-1], :3]) <= 1e-6:
        keep.pop()
    if len(keep) < 3:
        return
    arr = arr[keep]
    pts = arr[:, :3]
    norms = arr[:, 3:]
    nlen = np.linalg.norm(norms, axis=1, keepdims=True)
    norms = np.where(nlen > 1e-9, norms / np.maximum(nlen, 1e-9), np.array([0.0, 0.0, 1.0]))
    valid = []
    for i in range(1, len(pts) - 1):
        if np.linalg.norm(np.cross(pts[i] - pts[0], pts[i + 1] - pts[0])) > 1e-9:
            valid.append((0, i, i + 1))
    if valid:
        mesh.add(pts, valid, norms)


def landing_lights(assembly, base):
    """Cut a real leading-edge recess in HighWingTrim and build dual PAR-36 lights + flush lens."""
    bay_x0, bay_x1 = -3.225, -2.895
    bay_depth = 0.052

    def y_apex(x):
        return 0.4416 + 0.0575 * (x + 3.06)

    def y_cut(x):
        return y_apex(x) - bay_depth

    # 1. Cut the exact leading-edge light bay out of HighWingTrim (outside the [0.6, 2.5] m LEMAC zone),
    #    preserving exact original vertex normals everywhere on the wing.
    wing_prim = UsdGeom.Mesh(base.GetPrimAtPath("/C172/Airframe/HighWingTrim"))
    w_pts = np.asarray(wing_prim.GetPointsAttr().Get(), dtype=float)
    w_nrm = np.asarray(wing_prim.GetNormalsAttr().Get(), dtype=float)
    w_faces = np.asarray(wing_prim.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
    w_vn = np.hstack((w_pts, w_nrm))
    cut_wing = assembly.group("Airframe", "wing_structure")("WhitePaint", "HighWingTrim")
    for f in w_faces:
        tri = [w_vn[f[0]], w_vn[f[1]], w_vn[f[2]]]
        if (
            max(v[0] for v in tri) <= bay_x0 + 1e-6
            or min(v[0] for v in tri) >= bay_x1 - 1e-6
            or max(v[1] - y_cut(v[0]) for v in tri) <= 1e-6
        ):
            cut_wing.add(w_pts[f], [(0, 1, 2)], w_nrm[f])
            continue
        left = _clip_polygon_vn(tri, lambda v: bay_x0 - v[0])
        mid_right = _clip_polygon_vn(tri, lambda v: v[0] - bay_x0)
        right = _clip_polygon_vn(mid_right, lambda v: v[0] - bay_x1)
        mid = _clip_polygon_vn(mid_right, lambda v: bay_x1 - v[0])
        aft = _clip_polygon_vn(mid, lambda v: y_cut(v[0]) - v[1])
        for poly in (left, right, aft):
            _fan_polygon_vn(poly, cut_wing)

    # Exact airfoil Z bounds at any (x, y) sampled from the original HighWingTrim skin.
    wing_z = Skin(base, ["HighWingTrim"], 2)

    def z_bounds(x, y):
        zb = float(wing_z.point((x, y), -1)[2])
        zt = float(wing_z.point((x, y), 1)[2])
        return zb, zt

    def nose_point(x, theta, radial_offset=0.0):
        """Smooth NACA 2412 leading-edge nose point from lower cutout (-pi/2) to upper cutout (+pi/2)."""
        yc = y_cut(x)
        ya = y_apex(x) + 0.0008
        zb, zt = z_bounds(x, yc)
        h = zt - zb
        z_le = zb + 0.56 * h
        c = max(float(np.cos(theta)), 0.0)
        s = float(np.sin(theta))
        py = yc + (ya - yc) * (c ** 0.85)
        if s >= 0.0:
            pz = z_le + (zt - z_le) * s
        else:
            pz = z_le + (z_le - zb) * s
        if radial_offset != 0.0:
            # Outward airfoil nose normal in YZ plane.
            ny = max(c, 0.0)
            nz = s * (ya - yc) / max(0.5 * h, 1e-4)
            n = np.array([0.0, ny, nz])
            n /= max(float(np.linalg.norm(n)), 1e-9)
            return np.array([x, py, pz]) + radial_offset * n
        return np.array([x, py, pz])

    def nose_normal(x, theta):
        p0 = nose_point(x, theta, 0.0)
        p1 = nose_point(x, theta, 0.01)
        return unit(p1 - p0)

    housing = assembly.group("Airframe/WingLights", "wing_hardware")
    lights = assembly.group("Airframe", "landing_light")
    cover = assembly.group("Airframe/WingLights", "cabin_glass")

    xs_grid = np.linspace(bay_x0, bay_x1, 17)
    thetas = np.linspace(-0.5 * np.pi, 0.5 * np.pi, 25)
    span_vec = unit(np.array([bay_x1 - bay_x0, y_apex(bay_x1) - y_apex(bay_x0), 0.0]))
    fwd = unit(np.cross(Z, span_vec))
    up = np.cross(span_vec, fwd)

    # 2. Recessed dark anodized light bay enclosure (back bulkhead, ceiling, floor, end cheeks, divider).
    bay = housing("AnodizedBlack")
    back_off = 0.008

    def add_quad(p0, p1, p2, p3, hint):
        n = np.cross(p1 - p0, p2 - p0)
        if np.dot(n, hint) < 0:
            p1, p3 = p3, p1
        fan_polygon([p0, p1, p2, p3], bay)

    for i in range(len(xs_grid) - 1):
        x0, x1 = float(xs_grid[i]), float(xs_grid[i + 1])
        yc0, yc1 = y_cut(x0), y_cut(x1)
        yb0, yb1 = yc0 - back_off, yc1 - back_off
        zb0, zt0 = z_bounds(x0, yc0)
        zb1, zt1 = z_bounds(x1, yc1)
        # Back bulkhead facing forward (+fwd).
        add_quad(
            np.array([x0, yb0, zb0 - 0.001]),
            np.array([x1, yb1, zb1 - 0.001]),
            np.array([x1, yb1, zt1 + 0.001]),
            np.array([x0, yb0, zt0 + 0.001]),
            fwd,
        )
        # Upper bay ceiling facing down (-Z).
        add_quad(
            np.array([x0, yb0, zt0 - 0.0005]),
            np.array([x1, yb1, zt1 - 0.0005]),
            np.array([x1, yc1 + 0.002, zt1 - 0.0005]),
            np.array([x0, yc0 + 0.002, zt0 - 0.0005]),
            -Z,
        )
        # Lower bay floor facing up (+Z).
        add_quad(
            np.array([x0, yb0, zb0 + 0.0005]),
            np.array([x1, yb1, zb1 + 0.0005]),
            np.array([x1, yc1 + 0.002, zb1 + 0.0005]),
            np.array([x0, yc0 + 0.002, zb0 + 0.0005]),
            Z,
        )

    # Sealed left & right bay end-cheeks matching the exact airfoil nose curve.
    for x_end, inward in ((bay_x0, X), (bay_x1, -X)):
        yc = y_cut(x_end)
        yb = yc - back_off
        zb, zt = z_bounds(x_end, yc)
        hub = np.array([x_end, yb, 0.5 * (zb + zt)])
        curve = [nose_point(x_end, th, 0.0004) for th in thetas]
        ring = [np.array([x_end, yb, zb + 0.0005])] + curve + [np.array([x_end, yb, zt - 0.0005])]
        for a, b in zip(ring[:-1], ring[1:]):
            n = np.cross(a - hub, b - hub)
            pts_tri = [hub, a, b] if np.dot(n, inward) >= 0 else [hub, b, a]
            fan_polygon(pts_tri, bay)

    # Internal center divider baffle separating LandingLight and TaxiLight bays.
    x_mid = 0.5 * (bay_x0 + bay_x1)
    yc_m = y_cut(x_mid)
    zb_m, zt_m = z_bounds(x_mid, yc_m)
    bay.box(
        np.array([x_mid, yc_m + 0.012, 0.5 * (zb_m + zt_m)]),
        (0.003, 0.036, (zt_m - zb_m) - 0.008),
        0.001,
        1,
        (span_vec, fwd, up),
    )

    # 3. Contoured wraparound black anodized lens retainer frame (upper/lower flanges + curved end straps).
    def build_curved_strap(x_center, half_w, thickness):
        rings = []
        for th in thetas:
            p0 = nose_point(x_center - half_w, th, -0.0005)
            p1 = nose_point(x_center + half_w, th, -0.0005)
            p2 = nose_point(x_center + half_w, th, thickness)
            p3 = nose_point(x_center - half_w, th, thickness)
            rings.append(np.array([p0, p1, p2, p3]))
        bay.loft(rings)

    build_curved_strap(bay_x0, 0.007, 0.0022)
    build_curved_strap(bay_x1, 0.007, 0.0022)

    # Upper & lower horizontal retainer flange strips along the cutout rim.
    for sign, z_idx in ((1.0, 1), (-1.0, 0)):
        rings = []
        for xq in np.linspace(bay_x0 - 0.007, bay_x1 + 0.007, 17):
            yc = y_cut(xq)
            zb, zt = z_bounds(xq, yc)
            z_edge = zt if z_idx == 1 else zb
            za_b, za_t = z_bounds(xq, yc - 0.012)
            z_aft = za_t if z_idx == 1 else za_b
            p_aft_in = np.array([xq, yc - 0.012, z_aft - sign * 0.0006])
            p_fwd_in = np.array([xq, yc + 0.004, z_edge - sign * 0.0006])
            p_fwd_out = np.array([xq, yc + 0.004, z_edge + sign * 0.0020])
            p_aft_out = np.array([xq, yc - 0.012, z_aft + sign * 0.0020])
            ring = [p_aft_in, p_fwd_in, p_fwd_out, p_aft_out]
            if sign < 0:
                ring = ring[::-1]
            rings.append(np.array(ring))
        bay.loft(rings)

    # 12 perimeter stainless retainer screws (4 upper flange, 4 lower flange, 2 left strap, 2 right strap).
    for xq in (-3.195, -3.105, -3.015, -2.925):
        yc = y_cut(xq) - 0.0055
        zb, zt = z_bounds(xq, yc)
        housing("Fasteners").bar(
            np.array([xq, yc, zt + 0.0005]), np.array([xq, yc, zt + 0.0032]), 0.0022, 8
        )
        housing("Fasteners").bar(
            np.array([xq, yc, zb - 0.0005]), np.array([xq, yc, zb - 0.0032]), 0.0022, 8
        )
    for x_end in (bay_x0, bay_x1):
        for th in (-0.52, 0.52):
            sp = nose_point(x_end, th, 0.0018)
            sn = nose_normal(x_end, th)
            housing("Fasteners").bar(sp - 0.0015 * sn, sp + 0.0016 * sn, 0.0022, 8)

    # 4. Dual unobstructed circular PAR-36 lamps inside the recessed bay.
    for name, lx in (("LandingLight", -2.950), ("TaxiLight", -3.170)):
        yc = y_cut(lx)
        zb, zt = z_bounds(lx, yc)
        z_mid = 0.5 * (zb + zt)
        bowl = np.array([lx, yc - 0.005, z_mid])
        housing("Chrome").revolve(
            bowl,
            fwd,
            [
                (0.000, 0.007),
                (0.004, 0.016),
                (0.010, 0.0225),
                (0.016, 0.0255),
                (0.019, 0.0255),
                (0.019, 0.0230),
                (0.010, 0.0205),
                (0.004, 0.0135),
            ],
            32,
            True,
        )
        # Turned brushed retaining clamp ring around each PAR-36 lamp + 3 aiming screws.
        housing("Brushed").revolve(
            bowl + 0.0175 * fwd,
            fwd,
            [(0.0035, 0.0225), (0.0, 0.0225), (0.0, 0.0268), (0.0035, 0.0268)],
            32,
            True,
        )
        for ang_deg in (90.0, 210.0, 330.0):
            rad = np.deg2rad(ang_deg)
            sp = (
                bowl
                + 0.0205 * fwd
                + 0.0248 * (np.cos(rad) * span_vec + np.sin(rad) * up)
            )
            housing("Fasteners").bar(sp - 0.002 * fwd, sp + 0.0018 * fwd, 0.0018, 8)
        lights("LandingLens", name).revolve(
            bowl + 0.010 * fwd,
            fwd,
            [
                (0.000, 0.0215),
                (0.005, 0.0232),
                (0.009, 0.0215),
                (0.0125, 0.0155),
                (0.0145, 0.0070),
                (0.0152, 0.0018),
            ],
            32,
        )

    # 5. Flush curved clear acrylic leading-edge cover following the exact NACA 2412 nose contour.
    grid = np.empty((len(thetas), len(xs_grid), 3))
    for iz, th in enumerate(thetas):
        for ix, xq in enumerate(xs_grid):
            grid[iz, ix] = nose_point(float(xq), float(th), 0.0006)
    idx = np.arange(grid.size // 3).reshape(grid.shape[:2])
    # Outward winding: +iz goes bottom->top along nose, +ix goes outboard->inboard (+X); +Z x +X = +Y (outward).
    faces = triangles(idx[:-1, :-1], idx[1:, :-1], idx[1:, 1:], idx[:-1, 1:])
    cover("CoverGlass", "LandingLightCover").add(grid, faces)


def stall_warning(assembly, base, station=2.40, *, z=.722):
    """Flush pneumatic pickup on the port nose, outboard of the pitot."""
    wing = Skin(base, ["HighWingTrim"], 1)
    x = -station
    p = wing.point((z, x), 1)
    span = unit(wing.point((z, x + .022), 1) - wing.point((z, x - .022), 1))
    up = unit(wing.point((z + .008, x), 1) - wing.point((z - .008, x), 1))
    fwd = unit(np.cross(up, span))
    hw = assembly.group("Airframe/WingHardware", "cabin_exterior")
    # Form the painted return on the actual nose radius. The aft bank
    # is slightly proud, leaving a dark horizontal slot behind the lip.
    from skin_mesh import grid
    rings = []
    for w, h, r, lift in [(.026,.012,.003,-.00025),(.023,.010,.002,.0012),
                          (.020,.007,.0018,.0018),(.019,.006,.0015,.0003)]:
        rings.append(np.array([wing.point((z+dz,x+dx),1)+fwd*(lift-.07*dz)
                               for dx,dz in rounded(w,h,r,4)]))
    grid(hw("Enamel","StallWarningLip"),rings,True,True)
    inlet = hw("InletDark","StallWarningInlet")
    inlet.cap(rings[-1][::-1])
    for dx in (-.016, .016):
        for dz in (-.009, .009):
            q = wing.point((z + dz, x + dx), 1)
            hw("Fasteners").bar(q - .001 * fwd, q + .0005 * fwd, .0018, 8)


def pitot_probe(assembly, base, mount=(-1.6488, 0.3142), *, surveyed=False):
    """Heated port probe, seated inboard of the strut as seen in IMG_0445."""
    from skin_mesh import stud

    skin = Skin(base, ["HighWingTrim"], 2)
    hw = assembly.group("Airframe/WingHardware", "cabin_exterior")
    x, y = mount
    root = skin.point((x, y), -1)
    a, b = circle(40)
    seat = np.array([skin.point((x + 0.0155 * i, y + 0.027 * j), -1) for i, j in zip(a, b)])
    hw("DoorSeal").loft([seat[::-1] + 0.002 * Z, seat[::-1] - 0.001 * Z])
    sleeve = hw("WhitePaint", "PitotMast")
    rim = root + 0.0151 * np.outer(a, X) + 0.0265 * np.outer(b, Y) + 0.0009 * Y
    sleeve.loft([(seat + 0.0007 * Z)[::-1], (rim - 0.019 * Z)[::-1],
                 (rim - 0.026 * Z)[::-1]])
    if not surveyed:
        # Front, inboard and aft heads stand proud. The outboard one is countersunk.
        for dx, dy, recess in ((0.0002, 0.0427, -0.0014), (-0.0227, -0.0002, 0.0015),
                               (0.0256, 0.0001, -0.0003), (-0.0028, -0.0442, 0.0004)):
            foot = skin.point((x + dx, y + dy), -1)
            slope = skin.point((x + dx, y + dy + 0.001), -1) - foot
            stud(hw("Fasteners", "PitotBolts"), foot + recess * Z, unit(np.cross(slope, X)), 0.0055)
    # Clock the drives on the elliptical sleeve. The aft drive sits higher in
    # 0434. Only the outboard pair is resolved. Mirror it across the mast.
    aft = (3.55, .0147) if surveyed else (3.92, .0135)
    for angle, drop in ((2.51, .0147), aft, (-.7784, .0135), (.6416, .0138)):
        n = unit(np.cos(angle) * X + 0.57 * np.sin(angle) * Y)
        rim_point = 0.0151 * np.cos(angle) * X + 0.0265 * np.sin(angle) * Y
        p = root + rim_point + 0.0009 * Y - drop * Z
        stud(hw("Fasteners", "PitotCollar"), p - 0.0009 * n, n, 0.0041)
    # Oval stem gives way to a circular tube with a rounded turn and open bore.
    tube = hw("PitotAlloy" if surveyed else "ProbeSteel", "PitotTube")
    if surveyed:
        # 0432–34. Fit vectors from the flange, not absolute ray heights:
        # the observed foot itself is above the surveyed underside. The
        # broad oval rolls under at the heel before the round probe exits.
        pole = root + .0009*Y
        a, b = a[::-1], b[::-1]
        heel = pole - .0038*X - .0822*Z
        rings = []
        for depth in (.0245, .036, .045):
            c = pole - depth*Z - .0038*(depth-.0245)/.0316*X
            rings.append(c + .0151*np.outer(a, X) + .0265*np.outer(b, Y))
        for t in np.linspace(0., np.pi/2, 17):
            # Each generator turns on its own radius. The inside corner
            # is tighter than the outside, as in the 0434 side view.
            end = .013 + .018*b
            y = end - (end-.0265*b)*np.cos(t)
            z = .0184 - (.0184-.0094*b)*np.sin(t)
            r = .0151 - .0057*np.sin(t)**2
            rings.append(heel + r*np.outer(a, X) + np.outer(y, Y) + np.outer(z, Z))
        # Measured barrel is 19 mm across. Only the section aft of
        # the barrel has the full breadth of the heater housing.
        rings.append(heel + .032*Y + .0094*(np.outer(a,X) + np.outer(b,Z)))
        tube.loft(rings)
        # The wing station transform contributes the rest of the rake.
        forward = unit(Y + .032*Z)
        # The last 33 mm form the turned end. Keep the bore open.
        bend = heel + .032*Y - .04665*forward
        tip = hw("TurnedAluminium", "PitotNose")
        up = np.cross(X, forward)
        tip.loft([rings[-1]] + [bend + d*forward + .0094*(np.outer(a, X) + np.outer(b, up))
                                for d in (.056, .094, .127)])
    else:
        forward = unit(Y - .046 * X)
        across = unit(np.cross(forward, Z))
        bend = root + .0009 * Y - .089 * Z
        radius = .033
        path = [(bend + dz * Z, 0.) for dz in (.066, .052, .041)]
        path.extend((bend + radius * ((1 - np.cos(t)) * forward + (1 - np.sin(t)) * Z), t)
                    for t in np.linspace(0, np.pi / 2, 21))
        path.extend((bend + d * forward, np.pi / 2) for d in (.045, .071, .105, .127))
        rings = []
        for center, angle in path:
            tangent = np.sin(angle) * forward - np.cos(angle) * Z
            along = np.cross(tangent, across)
            taper = np.cos(angle)**2
            rx, ry = .0118 + .0033 * taper, .0118 + .0147 * taper
            rings.append(center + rx * np.outer(a, across) + ry * np.outer(b, along))
        tube.loft(rings[:-3])
        tip = hw("Brushed", "PitotNose")
        tip.loft(rings[-4:])
    nose = [
        (0.126, 0.0121), (0.129, 0.0121), (0.130, 0.0118), (0.132, 0.0121),
        (0.139, 0.0115), (0.146, 0.0100), (0.153, 0.0074), (0.159, 0.0033),
        (0.1595, 0.0029), (0.1595, 0.0021), (0.152, 0.0021),
    ]
    if surveyed:
        nose = [(d, max(.0021, r*.80)) for d, r in nose]
        drive = unit(-X+.65*up)
        stud(hw("ProbeSteel","PitotDrive"), bend+.130*forward+.009*drive,
             drive,.00155,recessed=True)
    tip.revolve(bend, forward, nose, 32)
    hw("HardRubber").bar(bend + 0.152 * forward, bend + 0.155 * forward, 0.0021, 24)


def fuel_vent_tube(assembly, base, *, mounted=None):
    """MM 28-20-00 Fig 207. The port ram opening faces forward behind the strut."""
    hw = assembly.group("Airframe/WingHardware", "cabin_exterior")
    if mounted is None:
        from stations import STRUT_X, STRUT_Y
        root = Skin(base, ["HighWingTrim"], 2).point((-STRUT_X+.023, STRUT_Y-.175), -1)
    else:
        # Follow the raked strut to the height of the mouth. Measure the
        # longitudinal setback from the trailing edge there, not at the roof.
        foot = np.array([-.536,.434,-.434])
        end = mounted.point((-2.535,.231),-1)
        root = end
        for _ in range(4):
            station = (root[2]-.09525-foot[2])/(end[2]-foot[2])
            x, y, _ = foot+station*(end-foot)
            root = mounted.point((x,y-.05784-.030226-.045),-1)
    hw("DoorSeal","VentGrommet").revolve(root,-Z,[
        (-.002,.011),(.0015,.011),(.003,.008),(.003,.0045),(-.002,.0045)
    ],16,True)
    # A quarter bend leads into the straight ram tube.
    path = [root+.002*Z, root-.07325*Z]
    for a in np.linspace(0,np.pi/2,9)[1:]:
        path.append(root+.022*(1-np.cos(a))*Y-(.07325+.022*np.sin(a))*Z)
    tip = root+.045*Y-.09525*Z
    tube = hw("TurnedAluminium","FuelVentTube")
    line = np.array(path+[tip])
    direction = unit(np.gradient(line, axis=0))
    a,b = circle(12)
    tube.loft([p+.0043*(np.outer(a,X)+np.outer(b,np.cross(d,X)))
               for p,d in zip(line,direction)],caps=False)
    tube.revolve(tip,Y,[(0,.0043),(.00035,.0039),(0,.0032),(-.006,.0032)],12,True)
    hw("InletDark","VentBore").bar(tip-.006*Y,tip-.003*Y,.0033,12)


def clip_polygon(poly, fn):
    """Sutherland-Hodgman clip of a 3D polygon keeping vertices with fn(p) >= 0."""
    if len(poly) < 3:
        return []
    out = []
    n = len(poly)
    for i in range(n):
        a = poly[i]
        b = poly[(i + 1) % n]
        fa, fb = fn(a), fn(b)
        if fa >= 0.0:
            out.append(a)
            if fb < 0.0:
                t = fa / (fa - fb)
                out.append(a + t * (b - a))
        elif fb >= 0.0:
            t = fa / (fa - fb)
            out.append(a + t * (b - a))
    return out


def fan_polygon(poly, mesh):
    """Triangulate a convex 3D polygon with its true flat normal."""
    if len(poly) < 3:
        return
    pts = np.asarray(poly, dtype=float)
    # Remove near-duplicate adjacent vertices.
    keep = [0]
    for i in range(1, len(pts)):
        if np.linalg.norm(pts[i] - pts[keep[-1]]) > 1e-6:
            keep.append(i)
    if len(keep) > 1 and np.linalg.norm(pts[keep[0]] - pts[keep[-1]]) <= 1e-6:
        keep.pop()
    if len(keep) < 3:
        return
    pts = pts[keep]
    tri_idx = [(0, i, i + 1) for i in range(1, len(pts) - 1)]
    # Check non-degenerate area.
    valid = []
    for i, j, k in tri_idx:
        if np.linalg.norm(np.cross(pts[j] - pts[i], pts[k] - pts[i])) > 1e-9:
            valid.append((i, j, k))
    if valid:
        mesh.add(pts, valid)


def elev_z_bounds(x, y):
    """Upper and lower surface Z of the starboard elevator airfoil wedge at (x, y)."""
    # Leading edge at y = 0.0018: z_top tapers 0.0302 -> 0.0262, z_bot tapers -0.0366 -> -0.0405.
    # Trailing edge at y = elev_te_y(x): both surfaces meet at z = 0.0125.
    u = np.clip((x - 0.025) / (1.4845 - 0.025), 0.0, 1.0)
    z_top_le = 0.0302 + u * (0.0262 - 0.0302)
    z_bot_le = -0.0366 + u * (-0.0405 - (-0.0366))
    y_te = elev_te_y(x)
    s = np.clip((y - y_te) / (0.0018 - y_te), 0.0, 1.0)
    return 0.0125 + s * (z_top_le - 0.0125), 0.0125 + s * (z_bot_le - 0.0125)


def elevator_trim_tab(assembly, base):
    """Cut a real starboard trim-tab opening in Elevator/Surface and build an articulated TrimTab."""
    el_path = "/C172/ControlSurfaces/Elevator/Surface"
    orig = UsdGeom.Mesh(base.GetPrimAtPath(el_path))
    pts = np.asarray(orig.GetPointsAttr().Get(), dtype=float)
    faces = np.asarray(orig.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)

    # Exact complement clipping against starboard cutout R = [TAB_X0, TAB_X1] x (-inf, elev_hinge_y(x)].
    cut_mesh = assembly.group("ControlSurfaces/Elevator", "elevator")("WhitePaint", "Surface")
    for f in faces:
        tri = [pts[f[0]], pts[f[1]], pts[f[2]]]
        if max(p[0] for p in tri) <= TAB_X0 + 1e-6 or min(p[0] for p in tri) >= TAB_X1 - 1e-6:
            fan_polygon(tri, cut_mesh)
            continue
        left = clip_polygon(tri, lambda p: TAB_X0 - p[0])
        mid_right = clip_polygon(tri, lambda p: p[0] - TAB_X0)
        right = clip_polygon(mid_right, lambda p: p[0] - TAB_X1)
        mid = clip_polygon(mid_right, lambda p: TAB_X1 - p[0])
        fwd = clip_polygon(mid, lambda p: p[1] - elev_hinge_y(p[0]))
        for poly in (left, right, fwd):
            fan_polygon(poly, cut_mesh)

    # Close the 3 internal bay walls of the cut elevator cleanly.
    def wall_quad(p0, p1, p2, p3, hint):
        n = np.cross(p1 - p0, p2 - p0)
        if np.dot(n, hint) < 0:
            p1, p3 = p3, p1
        fan_polygon([p0, p1, p2, p3], cut_mesh)

    zt0h, zb0h = elev_z_bounds(TAB_X0, elev_hinge_y(TAB_X0))
    zt1h, zb1h = elev_z_bounds(TAB_X1, elev_hinge_y(TAB_X1))
    # Forward hinge spar web facing aft (-Y).
    wall_quad(
        np.array([TAB_X0, elev_hinge_y(TAB_X0), zb0h]),
        np.array([TAB_X1, elev_hinge_y(TAB_X1), zb1h]),
        np.array([TAB_X1, elev_hinge_y(TAB_X1), zt1h]),
        np.array([TAB_X0, elev_hinge_y(TAB_X0), zt0h]),
        -Y,
    )
    # Inboard cheek facing +X and outboard cheek facing -X (triangular to trailing edge).
    for x_w, hint in ((TAB_X0, X), (TAB_X1, -X)):
        zt, zb = elev_z_bounds(x_w, elev_hinge_y(x_w))
        p_te = np.array([x_w, elev_te_y(x_w), 0.0125])
        p_top = np.array([x_w, elev_hinge_y(x_w), zt])
        p_bot = np.array([x_w, elev_hinge_y(x_w), zb])
        n = np.cross(p_top - p_te, p_bot - p_te)
        if np.dot(n, hint) < 0:
            p_top, p_bot = p_bot, p_top
        fan_polygon([p_te, p_top, p_bot], cut_mesh)

    # Articulated sculpted TrimTab inside the cutout with 2.5 mm gap + piano hinge + control horn.
    xm = 0.5 * (TAB_X0 + TAB_X1)
    yh_m = elev_hinge_y(xm)
    zt_m, zb_m = elev_z_bounds(xm, yh_m)
    hinge_origin = np.array([xm, yh_m, 0.5 * (zt_m + zb_m)])
    hinge_axis = unit(np.array([1.0, ELEV_TE_SLOPE, 0.0]))
    tab_joints = [("trim_elevator", hinge_origin, hinge_axis, -1.0, False)]
    tab_group = assembly.group("ControlSurfaces/Elevator/TrimTab", "elevator", tab_joints)
    tab = tab_group("WhitePaint", "Surface")

    tx0, tx1 = TAB_X0 + TAB_GAP, TAB_X1 - TAB_GAP
    # Build airfoil cross-section rings from tx0 to tx1 (leading-edge nose roll to trailing edge).
    loops = []
    for x in np.linspace(tx0, tx1, 13):
        yh = elev_hinge_y(x) - TAB_GAP
        yt = elev_te_y(x)
        zt, zb = elev_z_bounds(x, yh)
        zm = 0.5 * (zt + zb)
        r_le = 0.5 * (zt - zb)
        # Counter-clockwise in YZ looking along +X (outward along +X): Y x Z = +X.
        prof = [
            (yt, 0.0125 - 0.0014),
            (yh - 0.004, zb),
            (yh + 0.0005, zm - 0.72 * r_le),
            (yh + 0.0022, zm),
            (yh + 0.0005, zm + 0.72 * r_le),
            (yh - 0.004, zt),
            (yt, 0.0125 + 0.0014),
        ]
        loops.append([(x, py, pz) for py, pz in prof])
    tab.loft(loops)

    # Subtle Cessna pressed chordwise stiffening ribs on upper and lower trim-tab skins.
    ribs = tab_group("WhitePaint", "Pressings")
    for rx in np.linspace(tx0 + 0.045, tx1 - 0.045, 7):
        yh = elev_hinge_y(rx) - 0.016
        yt = elev_te_y(rx) + 0.012
        for surf in (-1, 1):
            zt_f, zb_f = elev_z_bounds(rx, yh)
            zt_a, zb_a = elev_z_bounds(rx, yt)
            z_f = zt_f if surf > 0 else zb_f
            z_a = zt_a if surf > 0 else zb_a
            ribs.bar((rx, yh, z_f + surf * 0.001), (rx, yt, z_a + surf * 0.001), 0.0024, 6)

    # Piano-hinge barrel knuckles along the swept hinge line.
    h0 = np.array([tx0 + 0.01, elev_hinge_y(tx0 + 0.01), hinge_origin[2]])
    h1 = np.array([tx1 - 0.01, elev_hinge_y(tx1 - 0.01), hinge_origin[2]])
    tab_group("Brushed", "Hinge").bar(h0, h1, 0.0032, 12)

    # Under-elevator trim-tab control horn, riveted doubler, forked clevis & streamlined actuator fairing.
    hx = 0.36
    hy = elev_hinge_y(hx) - 0.024
    _, hzb = elev_z_bounds(hx, hy)
    # Riveted teardrop horn base plate + tapered white control horn on TrimTab.
    tab_group("Fasteners", "HornBase").box((hx, hy, hzb - 0.0015), (0.018, 0.036, 0.003), 0.005, 2)
    horn_loops = []
    for dz, w, d in ((0.000, 0.008, 0.030), (-0.014, 0.0065, 0.022), (-0.028, 0.005, 0.013)):
        sec = rounded(w, d, 0.002, 2)
        horn_loops.append(np.array([hx, hy, hzb + dz]) + np.outer(sec[:, 0], X) + np.outer(sec[:, 1], Y))
    tab_group("WhitePaint", "Horn").loft(horn_loops[::-1])
    tab_group("Chrome", "ClevisPin").bar((hx - 0.007, hy, hzb - 0.024), (hx + 0.007, hy, hzb - 0.024), 0.0024, 10)
    # Fixed elevator-side streamlined actuator pushrod fairing + clevis yoke + threaded pushrod.
    el_hw = assembly.group("ControlSurfaces/Elevator", "elevator")
    _, hzb_fwd = elev_z_bounds(hx, hy + 0.165)
    fair_loops = []
    for y_off, w, h in (
        (0.068, 0.016, 0.014),
        (0.095, 0.026, 0.020),
        (0.140, 0.024, 0.018),
        (0.185, 0.016, 0.012),
        (0.215, 0.007, 0.005),
    ):
        _, zb_s = elev_z_bounds(hx, hy + y_off)
        sec = rounded(w, h, 0.004, 3)
        ring = np.array([hx, hy + y_off, zb_s - 0.5 * h + 0.003]) + np.outer(sec[:, 0], X) + np.outer(sec[:, 1], Z)
        fair_loops.append(ring[::-1])
    el_hw("WhitePaint", "TrimActuatorShroud").loft(fair_loops)
    el_hw("InletDark", "TrimPushrodSlot").box((hx, hy + 0.072, hzb - 0.012), (0.010, 0.016, 0.010), 0.003, 2)
    # Forked clevis yoke straddling the horn + jam nut + stainless pushrod into fairing.
    for dx in (-0.0045, 0.0045):
        el_hw("Forging", "TrimClevis").box(
            (hx + dx, hy + 0.009, hzb - 0.024), (0.0024, 0.020, 0.0075), 0.001, 1
        )
    el_hw("Brushed", "TrimJamNut").bar(
        (hx, hy + 0.019, hzb - 0.023), (hx, hy + 0.027, hzb - 0.022), 0.0046, 6
    )
    el_hw("Chrome", "TrimPushrod").bar(
        (hx, hy + 0.024, hzb - 0.022), (hx, hy + 0.125, hzb_fwd - 0.008), 0.0028, 10
    )


def rudder_tail_light(assembly, base):
    """Sculpted streamlined tail-light fairing, reflector and domed clear lens on Rudder."""
    rud = assembly.group("ControlSurfaces/Rudder", "rudder")
    # Rudder trailing edge at z = 0.125 sits at (-0.015, -0.604, 0.125) in Rudder local frame.
    c = np.array([-0.015, -0.604, 0.125])
    # Streamlined white shroud straddling the rudder trailing edge.
    rud("WhitePaint", "TailLightShroud").revolve(
        c + 0.030 * Y,
        -Y,
        [
            (0.000, 0.007),
            (0.012, 0.015),
            (0.028, 0.0175),
            (0.042, 0.0165),
            (0.048, 0.0145),
        ],
        24,
    )
    rud("DoorSeal", "TailLightSeal").bar(c - 0.015 * Y, c - 0.020 * Y, 0.0152, 20)
    rud("Chrome", "TailLightReflector").bar(c - 0.019 * Y, c - 0.022 * Y, 0.0128, 20)
    rud("LensClear", "TailLight").revolve(
        c - 0.019 * Y,
        -Y,
        [
            (0.000, 0.0135),
            (0.008, 0.0142),
            (0.016, 0.0122),
            (0.022, 0.0082),
            (0.025, 0.0025),
        ],
        24,
    )


def static_wick(group, base_pt, prefix, length=0.105):
    """Molded conductive mounting shoe + 2 rivets + tapered fiberglass rod + discharge tip."""
    p = np.asarray(base_pt, dtype=float)
    if length > .15:
        # A thin folded mounting tag follows the falling upper skin.
        forward = unit(Y + .033 * Z)
        normal = np.cross(X, forward)
        pad = p + .0017 * Z
        group("Brushed", prefix + "Base").box(
            pad + .023 * forward, (.010, .0017, .053), .004, 3, (X, normal, -forward))
        for dy in (.010, .039):
            a = pad + dy * forward
            group("Fasteners", prefix + "Rivets").bar(a - .002*Z, a + .0017*Z, .0019, 8)
        bend = pad - .043*Y + .004*Z
        end = pad - length*Y - .012*Z - np.sign(p[0])*.009*X
        group("Brushed", prefix).sweep([pad, bend, (bend + end)*.5, end],
                                       [.002, .0015, .0011, .0009], X, 8)
        group("Chrome", prefix + "Tip").bar(end, end - .013 * Y, .001, 8, tip=.0007)
        return
    # Tapered black conductive base mounted flush onto trailing edge.
    group("HardRubber", prefix + "Base").box(p + 0.008 * Y, (0.009, 0.028, 0.0065), 0.0024, 2)
    for dy in (0.004, 0.015):
        group("Fasteners", prefix + "Rivets").bar(
            p + dy * Y - 0.0038 * Z, p + dy * Y + 0.0038 * Z, 0.0014, 6
        )
    if prefix == "LowerWick":
        # Port view 0448. Straight through the ferrule, then a small
        # set downwards near the end of the flexible section.
        elbow = p - .090*Y
        end = p - .152*Y - .003*Z
        group("HardRubber", prefix).sweep([p, elbow, end], [.0023, .0018, .0013], X, 8)
        group("Brushed", prefix + "Tip").bar(end, end - .012*Y - .003*Z, .0014, 8, tip=.0009)
        return
    group("BrakeSteel", prefix).bar(p - 0.004 * Y, p - (length + 0.004) * Y, 0.0024, 10, tip=0.0014)
    group("Chrome", prefix + "Tip").bar(
        p - (length + 0.002) * Y, p - (length + 0.014) * Y, 0.0016, 8, tip=0.0007
    )


def trailing_edge_point(pts, x_target):
    """Interpolate the aftmost trailing-edge (y, z) at span station x_target."""
    # Group vertices by x within 30 mm bins and pick aftmost y in each bin.
    xs = np.unique(np.round(pts[:, 0], 2))
    te = []
    for ux in xs:
        m = pts[np.abs(pts[:, 0] - ux) < 0.03]
        if len(m):
            te.append(m[np.argmin(m[:, 1])])
    te = np.array(te)
    te = te[np.argsort(te[:, 0])]
    return np.array(
        [x_target, float(np.interp(x_target, te[:, 0], te[:, 1])), float(np.interp(x_target, te[:, 0], te[:, 2]))]
    )


def static_wicks(assembly, base):
    """All 7 static dischargers seated flush on their actual moving control surface trailing edges."""
    for hand, xs in (("Left", (-0.95, -0.55)), ("Right", (0.95, 0.55))):
        path = "ControlSurfaces/Aileron" + hand
        pts = np.asarray(UsdGeom.Mesh(base.GetPrimAtPath("/C172/" + path + "/Surface")).GetPointsAttr().Get())
        grp = assembly.group(path, "aileron_" + hand.lower())
        for label, sx in zip(("Outer", "Inner"), xs):
            static_wick(grp, trailing_edge_point(pts, sx), "StaticWick" + label)

    el_grp = assembly.group("ControlSurfaces/Elevator", "elevator")
    for label, sx in (("Left", -1.30), ("Right", 1.30)):
        # Symmetric elevator trailing edge formula (exact on starboard, mirrored on port).
        y_te = elev_te_y(abs(sx))
        static_wick(el_grp, np.array([sx, y_te, 0.0125]), "StaticWick" + label)

    # Rudder upper static wick seated flush on actual rudder trailing edge at z = 1.62.
    rpts = np.asarray(
        UsdGeom.Mesh(base.GetPrimAtPath("/C172/ControlSurfaces/Rudder/Surface")).GetPointsAttr().Get()
    )
    # Rudder trailing edge runs linearly from (-0.0151, -0.6042, 0.1256) to (-0.014, -1.1168, 1.7556).
    t_z = (1.62 - 0.1256) / (1.7556 - 0.1256)
    r_te = np.array([-0.0151, -0.6042, 0.1256]) + t_z * np.array(
        [-0.014 - (-0.0151), -1.1168 - (-0.6042), 1.7556 - 0.1256]
    )
    rud_grp = assembly.group("ControlSurfaces/Rudder", "rudder")
    static_wick(rud_grp, r_te, "StaticWick")


def empennage_details(assembly, base):
    """H-stab root fairings, dorsal-fin seams, rudder/elevator hinges, mass-balance horns & rudder tab."""
    tail_hw = assembly.group("Airframe/EmpennageHardware", "cabin_exterior")
    fus_x = Skin(base, ["CabinWhite", "CabinTrim"], 0)
    ht_z = Skin(base, ["CabinWhite", "CabinTrim"], 2)

    # 1. Sculpted horizontal-stabilizer root fairings & dorsal-fin-to-tailcone seams (both sides).
    for side in (-1, 1):
        # Smooth aerodynamic fillet along the horizontal-stabilizer root junction (y in [-4.80, -4.22]).
        ys_ht = np.linspace(-4.78, -4.22, 10)
        upper_fillet, lower_fillet = [], []
        for yq in ys_ht:
            x_wall = fus_x.point((yq, -0.14), side)[0] if yq < -4.55 else fus_x.point((yq, -0.30), side)[0] * 0.85
            x_h = side * max(abs(x_wall) + 0.035, 0.18)
            zt = ht_z.point((x_h, yq), 1)[2]
            zb = ht_z.point((x_h, yq), -1)[2]
            taper = np.sin(np.pi * (yq - (-4.82)) / ((-4.18) - (-4.82)))
            r_f = 0.011 + 0.010 * max(taper, 0.0)
            upper_fillet.append(np.array([x_wall + side * 0.006, yq, zt + 0.004]))
            lower_fillet.append(np.array([x_wall + side * 0.006, yq, zb - 0.004]))
            # Root fairing fastener rivets along the upper fillet flange.
            if int(round((yq + 4.78) / 0.062)) % 2 == 0:
                rp = np.array([x_wall + side * (0.012 + 0.006 * taper), yq, zt + 0.006])
                tail_hw("Fasteners").bar(rp - 0.002 * Z, rp + 0.0025 * Z, 0.0018, 6)
        tail_hw("WhitePaint").sweep(
            upper_fillet, [0.002, 0.009, 0.013, 0.014, 0.014, 0.014, 0.013, 0.012, 0.008, 0.002], X, 10
        )
        tail_hw("WhitePaint").sweep(
            lower_fillet, [0.002, 0.008, 0.012, 0.013, 0.013, 0.013, 0.012, 0.011, 0.007, 0.002], X, 10
        )
        tail_hw("Seam").sweep(
            [p + np.array([side * 0.011, 0.0, 0.002]) for p in upper_fillet], 0.0018, Z, 6
        )
        # Dorsal-fin-to-tailcone sheet-metal junction seam on both sides (y = -4.55 to -2.75).
        dorsal_pts = []
        for yq, zq in (
            (-2.78, 0.108),
            (-3.05, 0.082),
            (-3.35, 0.048),
            (-3.65, 0.018),
            (-3.95, -0.018),
            (-4.25, -0.055),
            (-4.52, -0.095),
        ):
            try:
                p = fus_x.point((yq, zq), side, 0.0018)
                dorsal_pts.append(p)
            except ValueError:
                pass
        if len(dorsal_pts) >= 2:
            tail_hw("Seam").sweep(dorsal_pts, 0.0022, Z, 6)

    # 2. Four horizontal-stabilizer-to-elevator hinge brackets & pins (y = -4.85, z = -0.22).
    for ex in (-1.22, -0.38, 0.38, 1.22):
        pin = np.array([ex, -4.850, -0.222])
        for dx in (-0.010, 0.010):
            tail_hw("Forging").box(
                pin + np.array([dx, 0.022, -0.010]), (0.0045, 0.044, 0.014), 0.0015, 2
            )
        tail_hw("Chrome").bar(pin - 0.014 * X - 0.010 * Z, pin + 0.014 * X - 0.010 * Z, 0.0034, 10)

    # 3. Elevator outboard counterweight mass-balance horn details on ControlSurfaces/Elevator.
    el_grp = assembly.group("ControlSurfaces/Elevator", "elevator")
    for side in (-1, 1):
        # Local elevator coords (origin = [0, -4.85, -0.22]); tip notch sits at |x| = 1.44.
        bx = side * 1.445
        el_grp("WhitePaint", "BalanceHorn").box((bx, -0.028, -0.006), (0.048, 0.056, 0.050), 0.012, 3)
        for dz in (-0.026, 0.014):
            el_grp("Fasteners", "BalanceBolts").bar(
                (bx, -0.024, dz - 0.002), (bx, -0.024, dz + 0.003), 0.0030, 8
            )

    # 4. Three vertical-fin-to-rudder hinge brackets along the swept rudder hinge line.
    # Rudder hinge axis runs from (0, -4.86, -0.447) with slope dy/dz = -0.261309 / 0.965255 = -0.270715.
    rud_origin = np.array([-0.011, -4.860, -0.447])
    rud_slope = -0.261309 / 0.965255
    for z_loc in (0.14, 0.78, 1.46):
        hp = rud_origin + np.array([0.0, rud_slope * z_loc, z_loc])
        for dz in (-0.012, 0.012):
            tail_hw("Forging").box(hp + np.array([0.0, 0.024, dz]), (0.026, 0.044, 0.005), 0.002, 2)
        tail_hw("Chrome").bar(hp - 0.016 * Z, hp + 0.016 * Z, 0.0036, 10)

    # 5. Rudder counterweight mass-balance horn + lower ground-adjustable trim tab on Rudder.
    rud_grp = assembly.group("ControlSurfaces/Rudder", "rudder")
    # Upper counterweight mass-balance cap plates & bolts near rudder top leading edge.
    for side in (-1, 1):
        rud_grp("Fasteners", "BalanceWeights").bar(
            (-0.012 + side * 0.018, -0.60, 1.72), (-0.012 + side * 0.026, -0.60, 1.72), 0.0036, 8
        )
        rud_grp("Fasteners", "BalanceWeights").bar(
            (-0.012 + side * 0.018, -0.58, 1.65), (-0.012 + side * 0.026, -0.58, 1.65), 0.0036, 8
        )
    # Lower rudder ground-adjustable trim tab seated flush on the exact swept rudder trailing edge
    # (z_loc = 0.42..0.66, where the straight aft trailing edge begins cleanly above the tail light).
    rud_mesh = UsdGeom.Mesh(base.GetPrimAtPath("/C172/ControlSurfaces/Rudder/Surface"))
    r_pts = np.asarray(rud_mesh.GetPointsAttr().Get(), dtype=float)
    r_faces = np.asarray(rud_mesh.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
    r_edges = []
    for a, b, c in r_faces:
        for u_i, v_i in ((a, b), (b, c), (c, a)):
            pu, pv = r_pts[u_i], r_pts[v_i]
            if pu[2] != pv[2]:
                r_edges.append((pu, pv) if pu[2] < pv[2] else (pv, pu))

    def rud_te(z_val):
        best = None
        for p0, p1 in r_edges:
            if p0[2] <= z_val <= p1[2]:
                t = (z_val - p0[2]) / (p1[2] - p0[2])
                p = p0 + t * (p1 - p0)
                if best is None or p[1] < best[1]:
                    best = p
        return best

    p_bot = rud_te(0.42)
    p_top = rud_te(0.66)
    tab_up = unit(p_top - p_bot)
    # Bend ~3.5 deg to port (-X) for cruise P-factor trim on right-turning IO-360.
    tab_aft = unit(np.array([-0.061, -0.998, 0.0]))
    tab_side = unit(np.cross(tab_aft, tab_up))
    tab_aft = np.cross(tab_up, tab_side)
    # Seat tab & riveted flange directly onto the actual trailing edge (overlapping 9 mm forward).
    tab_len = float(np.linalg.norm(p_top - p_bot))
    tab_c = 0.5 * (p_bot + p_top) + 0.014 * tab_aft
    rud_grp("WhitePaint", "GroundTrimTab").box(
        tab_c, (0.0026, 0.036, tab_len), 0.0008, 1, (tab_side, tab_aft, tab_up)
    )
    flange_c = 0.5 * (p_bot + p_top) - 0.006 * tab_aft
    rud_grp("Brushed", "GroundTrimFlange").box(
        flange_c, (0.0058, 0.016, tab_len), 0.001, 1, (tab_side, tab_aft, tab_up)
    )
    for t in np.linspace(0.08, 0.92, 6):
        rp = p_bot + t * (p_top - p_bot) - 0.007 * tab_aft
        rud_grp("Fasteners", "GroundTrimRivets").bar(
            rp - 0.0040 * tab_side, rp + 0.0040 * tab_side, 0.0016, 6
        )


def build(assembly, base):
    wingtip_lights(assembly, base)
    landing_lights(assembly, base)
    stall_warning(assembly, base)
    pitot_probe(assembly, base)
    fuel_vent_tube(assembly, base)
    elevator_trim_tab(assembly, base)
    empennage_details(assembly, base)
    rudder_tail_light(assembly, base)
    static_wicks(assembly, base)

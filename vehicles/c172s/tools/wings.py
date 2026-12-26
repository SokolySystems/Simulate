"""Strut sections, sheet breaks, fuel caps, 10 wing drains, flap tracks, hinges, scoops and pressings."""

import numpy as np
from exterior import Skin
from pxr import UsdGeom
from surfaces import X, Y, Z, catmull_rom, circle, rounded, triangles, unit


def strut(assembly, side, hand):
    """Streamlined section between the two inherited attach points, with two flared cuffs."""
    root = np.array([-0.519 if side < 0 else 0.497, 0.468, -0.614])
    tip = np.array([-2.394 if side < 0 else 2.370, 0.18 if side < 0 else 0.166, 0.606])
    direction = unit(tip - root)
    guide = Y
    mesh = assembly.group("Airframe", "wing_strut")("WhitePaint", "LiftStrut" + hand)
    c, s = circle(24)
    section = np.column_stack((0.086 * c, 0.029 * s * (1 + 0.31 * c)))
    # Sample the open span too. End vertices alone are deep in the cuffs,
    # so a vertex occlusion bake would blacken the middle of the strut.
    t = np.array([0, 0.038, 0.066, 0.117, 0.230, 0.42, 0.64, 0.82, 0.934, 0.967, 1])
    mesh.sweep(root + np.outer(t, tip - root), 0.94 + 0.1 * t, guide, section=section)
    collar = rounded(0.175, 0.086, 0.041, 3)
    mesh.sweep(
        [root - 0.041 * direction, root + 0.027 * direction, root + 0.078 * direction],
        [1.35, 1.22, 0.98],
        guide,
        section=collar,
    )
    mesh.sweep(
        [tip - 0.062 * direction, tip, tip + 0.055 * direction, tip + 0.106 * direction],
        [1.04, 1.22, 1.37, 1.37],
        guide,
        section=collar,
    )


# Port wing underside, seen on both sides of the probe in 0432–0434.
PITOT_PORTS = ((-1.5246, 0.2752), (-1.735, 0.062))


def pitot_ports(mesh, skin, group, ports=None, mount=None):
    """Roll each cover over the wing section, with its three countersunk screws."""
    from skin_mesh import grid, joint, pierce, stud

    radial = np.column_stack(circle(48))
    # Distances from the lid centres in mm, from 0432–34. The two
    # triangles have different pitches. Keep the drives inside the roll.
    bolts = (
        ((-2.05, 70.1, 1.5), (-59.6, -30.2, 0.3), (59.35, -37.15, 1.5)),
        ((.98, 68.55, 1.6), (-59.95, -39.42, 1.55), (61., -32., 1.55)),
    )
    if ports is None:
        ports = zip(PITOT_PORTS, (.078,.080))
    # The two surveyed openings touch some of the same support triangles.
    # Replace one contiguous patch so the second cut cannot consume the first rim.
    ports = list(ports)
    rims = [np.array([skin.point(c + r * d, -1) for d in radial]) for c, r in ports]
    points = np.vstack(rims)[:, :2]
    center = (points.min(0) + points.max(0)) / 2
    guides = [] if mount is None else [
        skin.point(mount + [x, y], -1)
        for x in (-.019, 0., .019) for y in (-.033, 0., .033)
    ]
    pierce(mesh, center, np.ptp(points, axis=0)/2 + .004, 2, -1, rims[0],
           other_holes=rims[1:], guides=guides)
    for (center, radius), pattern, outer in zip(ports, bolts, rims):
        def loop(r, lift):
            return np.array([skin.point(center + r * d, -1, lift) for d in radial])

        lip = loop(radius - 0.0013, 0)
        joint(group("Seam"), outer, lip, -Z, 0.0025)
        lid = group("Enamel")
        rings = [lip, loop(radius - 0.003, 0.0009), loop(radius-.010, 0.0016),
                 loop(0.050, 0.0016), loop(0.032, 0.0016), loop(0.014, 0.0016)]
        grid(lid, rings, True, True)
        lid.cap(rings[-1][::-1])
        for dx, dy, lift in pattern:
            uv = center + 0.001 * (radius/.080) * np.array([dx, dy])
            p, n = skin.seat(uv, -1)
            stud(group("Fasteners", "InspectionScrews"),
                 p + 0.001 * lift * n, n, 0.0056)


def inspection(skin, group, xy):
    """Recessed ring, painted cover and four screw heads on the lower skin."""
    c, s = circle(24)
    path = xy + 0.069 * np.column_stack((c, s))
    skin.trace(group("Seam"), path, -1, 0.003, 0.0016, True)
    center = skin.point(xy, -1, 0.002)
    lid = np.array([skin.point(pt, -1, 0.002) for pt in path])
    ids = np.arange(len(path))
    group("WhitePaint").add(
        np.vstack([lid, center]),
        np.column_stack((ids, np.full(len(ids), len(ids)), np.roll(ids, -1))),
    )
    for i in range(0, 24, 6):
        p = skin.point(0.84 * path[i] + 0.16 * xy, -1, 0.003)
        group("Fasteners").bar(p + 0.003 * Z, p - 0.001 * Z, 0.0045, 6)


def fuel_quick_drain(skin, group, xy):
    """Flush Cessna CCA-1550 / S2106-1 pin-type fuel sump quick-drain valve on lower skin."""
    p = skin.point(xy, -1)
    # Recessed doubler collar seated flush in lower wing skin.
    group("DoorSeal").bar(p + 0.003 * Z, p - 0.0012 * Z, 0.0115, 18)
    group("Brushed").bar(p + 0.002 * Z, p - 0.0022 * Z, 0.0088, 16)
    # Turned brass hex valve body + central stainless spring-loaded push-pin + dark drain bore.
    group("Brass").revolve(
        p,
        -Z,
        [(0.0015, 0.0062), (0.0045, 0.0062), (0.0058, 0.0048), (0.0065, 0.0042)],
        6,
    )
    group("Chrome").bar(p - 0.0055 * Z, p - 0.0115 * Z, 0.0016, 10)
    group("HardRubber").bar(p - 0.0112 * Z, p - 0.0120 * Z, 0.0009, 8)


def fuel_cap(skin, group, side):
    """Photo-authentic red Cessna vented umbrella fuel cap, riveted collar and grounding jack."""
    cx, cy = side * 1.510, -0.098
    p = skin.point((cx, cy), 1)
    # Local upper-wing tangent frame so cap sits flush with wing camber/dihedral.
    px = skin.point((cx + 0.05, cy), 1)
    py = skin.point((cx, cy + 0.05), 1)
    tx = unit(px - p)
    ty = unit(py - p)
    n = unit(np.cross(tx, ty))
    ty = np.cross(n, tx)
    # Flush riveted aluminum adapter ring + recessed dark gasket well.
    group("DoorSeal").revolve(p, n, [(-0.004, 0.068), (0.0015, 0.068), (0.0025, 0.062)], 32)
    group("Brushed").revolve(
        p,
        n,
        [(-0.003, 0.065), (0.0020, 0.065), (0.0034, 0.060), (0.0036, 0.052)],
        32,
    )
    # 8 perimeter flush rivets around the aluminum filler adapter flange.
    for ang in np.arange(8) * (2.0 * np.pi / 8.0) + np.pi / 8.0:
        rp = p + 0.059 * (np.cos(ang) * tx + np.sin(ang) * ty)
        group("Fasteners").bar(rp - 0.001 * n, rp + 0.0038 * n, 0.0022, 8)
    # Red-painted Cessna umbrella fuel cap dome + rolled drip skirt.
    group("DoorSeal").bar(p + 0.002 * n, p + 0.006 * n, 0.053, 28)
    group("FuelCapRed").revolve(
        p,
        n,
        [
            (0.0055, 0.051),
            (0.0070, 0.0545),
            (0.0115, 0.0545),
            (0.0155, 0.049),
            (0.0185, 0.036),
            (0.0195, 0.016),
            (0.0198, 0.003),
        ],
        36,
    )
    # Raised chamfered finger-grip tab aligned chordwise + central pressure/vacuum vent pin.
    group("FuelCapRed").box(
        p + 0.0235 * n, (0.018, 0.086, 0.013), 0.0045, 3, (tx, ty, n), bevel=0.003
    )
    # Central stainless vent valve / retainer eyelet + dark vent orifice.
    group("Chrome").revolve(
        p + 0.029 * n, n, [(0.0, 0.0055), (0.0025, 0.0055), (0.004, 0.0040)], 14
    )
    group("HardRubber").bar(p + 0.032 * n, p + 0.0338 * n, 0.0020, 10)
    # Flush static refueling grounding jack receptacle inboard-aft of each fuel cap.
    gp = skin.point((side * 1.385, -0.155), 1)
    group("Brushed").bar(gp - 0.003 * n, gp + 0.0020 * n, 0.0095, 18)
    group("Brass").bar(gp + 0.0012 * n, gp + 0.0026 * n, 0.0062, 16)
    group("HardRubber").bar(gp + 0.0022 * n, gp + 0.0030 * n, 0.0030, 12)


def wing_tie_down(skin, group, side):
    """Forged tie-down eye bolted cleanly outboard of each wing-strut upper attach cuff."""
    # Left strut tip (-2.394, 0.180), cuff outer edge -2.521; right tip (+2.370, 0.166), outer +2.497.
    tx = -2.575 if side < 0 else 2.551
    ty = 0.180 if side < 0 else 0.166
    p = skin.point((tx, ty), -1)
    # Machined clevis attach boss + hex jam nut + forged circular steel tie-down eye.
    group("Forging").revolve(
        p, -Z, [(-0.004, 0.022), (0.006, 0.020), (0.014, 0.014), (0.018, 0.010)], 16
    )
    group("Fasteners").bar(p - 0.006 * Z, p - 0.012 * Z, 0.0155, 6)
    a, b = circle(20)
    eye = p - 0.039 * Z + 0.025 * (np.outer(a, X) + np.outer(b, Z))
    group("Brushed").sweep(eye, 0.0056, Y, 10, True)


def flap_tracks(assembly, base, skin, group, side, hand):
    """Two exposed slotted-flap track rails under each wing + moving flap carriage hangers."""
    flap_path = "ControlSurfaces/Flap" + hand
    flap_role = "flap_" + hand.lower()
    flap_prim = base.GetPrimAtPath("/C172/" + flap_path)
    flap_origin = np.asarray(UsdGeom.Xformable(flap_prim).ComputeLocalToWorldTransform(0))[3, :3]
    flap_grp = assembly.group(flap_path, flap_role)
    flap_skin = Skin(base, ["/C172/" + flap_path + "/Surface"], 2)

    for span in (0.98, 2.15):
        tx = side * span
        # Fixed streamlined track fairing/rail mounted to wing lower skin trailing-edge cove.
        p_fwd = skin.point((tx, -0.66), -1)
        p_mid = skin.point((tx, -0.82), -1)
        p_aft = skin.point((tx, -0.875), -1)
        # Riveted aluminum mounting flange flush on lower wing skin.
        group("Brushed").box(
            0.5 * (p_fwd + p_aft) - 0.002 * Z, (0.036, 0.225, 0.005), 0.004, 2
        )
        for dy in (-0.090, -0.030, 0.030, 0.090):
            for dx in (-0.012, 0.012):
                fp = skin.point((tx + dx, -0.77 + dy), -1, 0.002)
                group("Fasteners").bar(fp + 0.002 * Z, fp - 0.0025 * Z, 0.0020, 6)
        # Streamlined white-painted track beam extending aft under the flap cove.
        beam_loops = []
        for y_pos, z_top, z_bot, w in (
            (-0.66, p_fwd[2] + 0.004, p_fwd[2] - 0.012, 0.016),
            (-0.74, p_mid[2] + 0.004, p_mid[2] - 0.038, 0.020),
            (-0.85, p_aft[2] + 0.002, p_aft[2] - 0.048, 0.020),
            (-0.96, p_aft[2] - 0.012, p_aft[2] - 0.046, 0.017),
            (-1.02, p_aft[2] - 0.024, p_aft[2] - 0.038, 0.011),
        ):
            sec = rounded(w, max(z_top - z_bot, 0.008), 0.004, 3)
            cz = 0.5 * (z_top + z_bot)
            ring = np.array([tx, y_pos, cz]) + np.outer(sec[:, 0], X) + np.outer(sec[:, 1], Z)
            beam_loops.append(ring)
        group("WhitePaint").loft(beam_loops)
        # Dark recessed curved roller track slot on both sides of the rail.
        slot_pts = catmull_rom(
            [
                [tx, -0.73, p_mid[2] - 0.022],
                [tx, -0.85, p_aft[2] - 0.034],
                [tx, -0.97, p_aft[2] - 0.035],
            ],
            samples_per_seg=4,
        )
        for sx in (-0.0095, 0.0095):
            group("AnodizedBlack").sweep(slot_pts + sx * X, 0.0042, X, 8)

        # Moving flap carriage hanger arm + roller pin in Flap local coordinates.
        lx = tx - flap_origin[0]
        f_top = flap_skin.point((lx, -0.045), -1)
        h_bot = np.array([lx, -0.025, (p_aft[2] - 0.034) - flap_origin[2]])
        for sx in (-0.012, 0.012):
            flap_grp("Forging", "FlapHangers").bar(
                f_top + np.array([sx, 0.0, 0.004]), h_bot + np.array([sx, 0.0, 0.0]), 0.0042, 8
            )
        flap_grp("Chrome", "FlapRollers").bar(
            h_bot - 0.016 * X, h_bot + 0.016 * X, 0.0045, 10
        )


def aileron_hinges(base, skin, group, side, hand):
    """Three under-wing aileron hinge brackets and pushrod horn cutout per wing."""
    ail_path = "/C172/ControlSurfaces/Aileron" + hand + "/Surface"
    ail_prim = base.GetPrimAtPath("/C172/ControlSurfaces/Aileron" + hand)
    ail_xf = np.asarray(UsdGeom.Xformable(ail_prim).ComputeLocalToWorldTransform(0))
    pts = np.asarray(UsdGeom.Mesh(base.GetPrimAtPath(ail_path)).GetPointsAttr().Get(), dtype=float)
    wpts = pts @ ail_xf[:3, :3] + ail_xf[3, :3]

    def ail_le(x_val):
        # Linear interpolation of aileron leading edge (max Y) and lower Z across span.
        # Group by X bins to extract exact leading-edge hinge line.
        xs = np.unique(np.round(wpts[:, 0], 2))
        le = []
        for ux in xs:
            m = wpts[np.abs(wpts[:, 0] - ux) < 0.04]
            if len(m):
                i = np.argmax(m[:, 1])
                le.append([m[i, 0], m[i, 1], m[:, 2].min()])
        le = np.array(le)
        le = le[np.argsort(le[:, 0])]
        return np.array(
            [
                x_val,
                float(np.interp(x_val, le[:, 0], le[:, 1])),
                float(np.interp(x_val, le[:, 0], le[:, 2])),
            ]
        )

    for span in (2.78, 3.68, 4.58):
        hx = side * span
        le_pt = ail_le(hx)
        y_root = le_pt[1] + 0.065
        w_pt = skin.point((hx, y_root), -1)
        pin = np.array([hx, le_pt[1] + 0.006, le_pt[2] + 0.004])
        # Forked aluminum clevis ears bolted to wing lower rear spar + stainless pivot pin.
        for dx in (-0.011, 0.011):
            group("Forging").bar(
                w_pt + np.array([dx, 0.0, 0.004]), pin + np.array([dx, 0.0, -0.006]), 0.0048, 8
            )
        group("Chrome").bar(pin - 0.015 * X - 0.006 * Z, pin + 0.015 * X - 0.006 * Z, 0.0036, 10)
        group("Fasteners").bar(w_pt + 0.002 * Z, w_pt - 0.004 * Z, 0.0032, 6)

    # Aileron bellcrank pushrod exit cutout + angled stainless pushrod under the wing.
    px = side * 3.18
    le_p = ail_le(px)
    slot_c = skin.point((px, le_p[1] + 0.115), -1)
    group("InletDark").box(slot_c - 0.001 * Z, (0.022, 0.095, 0.006), 0.006, 2)
    group("Chrome").bar(
        slot_c + np.array([0.0, 0.020, 0.002]),
        np.array([px, le_p[1] - 0.018, le_p[2] - 0.010]),
        0.0036,
        10,
    )
    group("Forging").box(
        np.array([px, le_p[1] - 0.022, le_p[2] - 0.006]), (0.008, 0.022, 0.018), 0.002, 2
    )


def fresh_air_scoop(base, group, side):
    """Left & right wing-root fresh-air intake scoops outboard of the windshield posts."""
    wing_z = Skin(base, ["HighWingTrim"], 2)
    # Place cleanly outboard of the windshield post and the x = 0.68 wing-root panel seam.
    sx = side * 0.775
    p_aft_b = wing_z.point((sx, 0.365), -1)
    p_aft_t = wing_z.point((sx, 0.365), 1)
    p_le_b = wing_z.point((sx, 0.440), -1)
    p_le_t = wing_z.point((sx, 0.440), 1)
    z_mid = 0.5 * (p_le_b[2] + p_le_t[2])
    # Sculpted aerodynamic scoop fairing blended flush into the wing leading edge (wing_hardware).
    loops = []
    for y_pos, w, h, dz in (
        (0.365, 0.106, (p_aft_t[2] - p_aft_b[2]) * 0.46, 0.001),
        (0.410, 0.098, 0.044, 0.0005),
        (0.440, 0.088, 0.036, 0.000),
        (0.453, 0.080, 0.031, 0.000),
    ):
        sec = rounded(w, h, 0.009, 4)
        ring = np.array([sx, y_pos, z_mid + dz]) + np.outer(sec[:, 0], X) + np.outer(sec[:, 1], Z)
        loops.append(ring[::-1])
    group("WhitePaint").loft(loops)
    # Recessed dark intake mouth + fine stainless bug screen cross-bars + mounting rivets.
    mouth = np.array([sx, 0.453, z_mid])
    group("InletDark").box(mouth - 0.003 * Y, (0.068, 0.009, 0.022), 0.006, 3)
    for dx in np.linspace(-0.024, 0.024, 5):
        group("Brushed").bar(
            mouth + np.array([dx, 0.001, -0.009]), mouth + np.array([dx, 0.001, 0.009]), 0.0011, 6
        )
    for dz in (-0.0045, 0.0045):
        group("Brushed").bar(
            mouth + np.array([-0.030, 0.0015, dz]), mouth + np.array([0.030, 0.0015, dz]), 0.0011, 6
        )
    for dx in (-0.042, 0.042):
        for dz in (-0.011, 0.011):
            rp = np.array([sx + dx, 0.432, z_mid + dz])
            group("Fasteners").bar(rp - 0.002 * Y, rp + 0.002 * Y, 0.0018, 6)


def fittings(assembly, base, skin, group, side, hand):
    # Inspection plates on lower wing skin.
    for span, y in ((0.87, -0.37), (1.96, -0.43), (2.93, -0.32), (3.62, -0.42), (4.51, -0.38)):
        inspection(skin, group, np.array((side * span, y)))
    # 5 wet-wing fuel quick-drain sumps per wing (10 total; +3 nose-belly = 13-point C172S system).
    for span, y in (
        (0.95, 0.14),
        (1.78, 0.14),
        (0.82, -0.46),
        (1.48, -0.46),
        (2.16, -0.44),
    ):
        fuel_quick_drain(skin, group, np.array((side * span, y)))
    fuel_cap(skin, group, side)
    wing_tie_down(skin, group, side)
    flap_tracks(assembly, base, skin, group, side, hand)
    aileron_hinges(base, skin, group, side, hand)
    fresh_air_scoop(base, group, side)


def pressings(assembly, base, side, hand, flap):
    """Tapered chordwise ridges in the frame of each hinge, on both skins."""
    name = "Flap" if flap else "Aileron"
    path = "ControlSurfaces/" + name + hand
    skin = Skin(base, ["/C172/" + path + "/Surface"], 2)
    mesh = assembly.group(path, name.lower() + "_" + hand.lower())("WhitePaint", "Pressings")
    limit, count = (0.949, 21) if flap else (1.059, 23)
    for x in np.linspace(-limit, limit, count):
        fore = -0.043 if flap else -0.162 + 0.115 * side * x
        aft = -0.344 if flap else fore - 0.215
        station = [fore, fore - 0.014, aft + 0.014, aft]
        for surface in (-1, 1):
            rows = []
            for y, scale in zip(station, (0.14, 1, 1, 0.14)):
                row = [
                    skin.point((x + dx * surface * scale, y), surface, h * scale)
                    for dx, h in (
                        (-0.013, 0.0006),
                        (-0.005, 0.006),
                        (0.005, 0.006),
                        (0.013, 0.0006),
                    )
                ]
                rows.extend(row)
            base_index = np.arange(16).reshape(4, 4)[:-1, :-1]
            mesh.add(rows, triangles(base_index, base_index + 4, base_index + 5, base_index + 1))


def build(assembly, base):
    skin = Skin(base, ["HighWingTrim"], 2)
    group = assembly.group("Airframe/WingServices", "wing_hardware")
    seam = group("Seam")
    for side, hand in ((-1, "Left"), (1, "Right")):
        strut(assembly, side, hand)
        for surface in (-1, 1):
            for x, fore, aft in (
                (0.68, 0.460, -0.88),
                (1.295, 0.456, -0.88),
                (2.335, 0.455, -0.877),
                (2.592, 0.45, -0.95),
                (3.659, 0.389, -0.831),
                (4.789, 0.336, -0.69),
                (5.091, 0.32, -0.917),
            ):
                skin.trace(seam, [(x * side, fore), (x * side, aft)], surface, 0.003, 0.0015)
            for y in (0.181, -0.57):
                skin.trace(seam, [(0.602 * side, y), (5.133 * side, y)], surface, 0.0033, 0.0018)
        fittings(assembly, base, skin, group, side, hand)
        pressings(assembly, base, side, hand, True)
        pressings(assembly, base, side, hand, False)

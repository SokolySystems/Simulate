#!/usr/bin/env python3
"""Deterministic procedural OpenUSD (.usda) builder for the post-SM4 Hubble Space Telescope.

Emits `vehicles/hst/assets/hst_sm4.usda` (`upAxis = "Y"`, `metersPerUnit = 1.0`) with
triangulated `UsdGeomMesh` prims, vertex normals, UV coordinates, `UsdPreviewSurface` PBR
materials, and articulated `Xform` pivots for the aperture door and Solar Array III wings.

Coordinate convention (matching `vehicles/raketa`):
- Origin [0, 0, 0]: center of the aft Soft Capture Mechanism (SCM) capture plane (`/HST/SCM/DockingReference`).
- +Y: forward along the telescope optical axis (+V1), total length 13.20 m (y = 0.00..13.20 m).
- ±X: Solar Array III (SA3) drive axis (±V2), wingspan 18.70 m (|x| <= 9.35 m).
- ±Z: High-Gain Antenna (HGA) booms and aperture door hinge (±V3).
"""

from __future__ import annotations

import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT_USDA = ROOT / "assets" / "hst_sm4.usda"


def fmt_f(val: float) -> str:
    if abs(val) < 1e-9:
        val = 0.0
    s = f"{val:.6f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def fmt_vec3(v: tuple[float, float, float]) -> str:
    return f"({fmt_f(v[0])}, {fmt_f(v[1])}, {fmt_f(v[2])})"


def fmt_vec2(v: tuple[float, float]) -> str:
    return f"({fmt_f(v[0])}, {fmt_f(v[1])})"


def vec_sub(a: tuple[float, float, float], b: tuple[float, float, float]) -> tuple[float, float, float]:
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def vec_add(a: tuple[float, float, float], b: tuple[float, float, float]) -> tuple[float, float, float]:
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def vec_cross(a: tuple[float, float, float], b: tuple[float, float, float]) -> tuple[float, float, float]:
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def vec_norm(v: tuple[float, float, float]) -> tuple[float, float, float]:
    m = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if m < 1e-12:
        return (0.0, 1.0, 0.0)
    return (v[0] / m, v[1] / m, v[2] / m)


class TriMesh:
    """Flat-or-smooth triangulated mesh accumulator with per-vertex normals and UVs."""

    def __init__(self) -> None:
        self.points: list[tuple[float, float, float]] = []
        self.normals: list[tuple[float, float, float]] = []
        self.uvs: list[tuple[float, float]] = []
        self.indices: list[int] = []

    def add_tri(
        self,
        p0: tuple[float, float, float],
        p1: tuple[float, float, float],
        p2: tuple[float, float, float],
        n0: tuple[float, float, float] | None = None,
        n1: tuple[float, float, float] | None = None,
        n2: tuple[float, float, float] | None = None,
        uv0: tuple[float, float] = (0.0, 0.0),
        uv1: tuple[float, float] = (1.0, 0.0),
        uv2: tuple[float, float] = (1.0, 1.0),
    ) -> None:
        fn = vec_norm(vec_cross(vec_sub(p1, p0), vec_sub(p2, p0)))
        base = len(self.points)
        self.points.extend([p0, p1, p2])
        self.normals.extend([n0 or fn, n1 or fn, n2 or fn])
        self.uvs.extend([uv0, uv1, uv2])
        self.indices.extend([base, base + 1, base + 2])

    def add_quad(
        self,
        p0: tuple[float, float, float],
        p1: tuple[float, float, float],
        p2: tuple[float, float, float],
        p3: tuple[float, float, float],
        n0: tuple[float, float, float] | None = None,
        n1: tuple[float, float, float] | None = None,
        n2: tuple[float, float, float] | None = None,
        n3: tuple[float, float, float] | None = None,
    ) -> None:
        self.add_tri(p0, p1, p2, n0, n1, n2, (0.0, 0.0), (1.0, 0.0), (1.0, 1.0))
        self.add_tri(p0, p2, p3, n0, n2, n3, (0.0, 0.0), (1.0, 1.0), (0.0, 1.0))


def add_box(
    mesh: TriMesh,
    xmin: float,
    xmax: float,
    ymin: float,
    ymax: float,
    zmin: float,
    zmax: float,
) -> None:
    p = [
        (xmin, ymin, zmin),
        (xmax, ymin, zmin),
        (xmax, ymax, zmin),
        (xmin, ymax, zmin),
        (xmin, ymin, zmax),
        (xmax, ymin, zmax),
        (xmax, ymax, zmax),
        (xmin, ymax, zmax),
    ]
    faces = [
        (0, 3, 2, 1, (0.0, 0.0, -1.0)),
        (4, 5, 6, 7, (0.0, 0.0, 1.0)),
        (0, 1, 5, 4, (0.0, -1.0, 0.0)),
        (2, 3, 7, 6, (0.0, 1.0, 0.0)),
        (0, 4, 7, 3, (-1.0, 0.0, 0.0)),
        (1, 2, 6, 5, (1.0, 0.0, 0.0)),
    ]
    for a, b, c, d, n in faces:
        mesh.add_quad(p[a], p[b], p[c], p[d], n, n, n, n)


def add_y_frustum(
    mesh: TriMesh,
    y0: float,
    r0: float,
    y1: float,
    r1: float,
    segments: int = 32,
    cap_bottom: bool = True,
    cap_top: bool = True,
    phase: float = 0.0,
) -> None:
    dy = y1 - y0
    dr = r0 - r1
    slope_len = math.hypot(dy, dr)
    ny_slope = dr / slope_len if slope_len > 1e-12 else 0.0
    nr_slope = dy / slope_len if slope_len > 1e-12 else 1.0
    for i in range(segments):
        a0 = phase + 2.0 * math.pi * i / segments
        a1 = phase + 2.0 * math.pi * (i + 1) / segments
        c0, s0 = math.cos(a0), math.sin(a0)
        c1, s1 = math.cos(a1), math.sin(a1)
        p00 = (r0 * c0, y0, r0 * s0)
        p10 = (r0 * c1, y0, r0 * s1)
        p11 = (r1 * c1, y1, r1 * s1)
        p01 = (r1 * c0, y1, r1 * s0)
        n0 = (nr_slope * c0, ny_slope, nr_slope * s0)
        n1 = (nr_slope * c1, ny_slope, nr_slope * s1)
        mesh.add_quad(p00, p01, p11, p10, n0, n0, n1, n1)
        if cap_bottom and r0 > 1e-9:
            mesh.add_tri((0.0, y0, 0.0), p00, p10, (0.0, -1.0, 0.0), (0.0, -1.0, 0.0), (0.0, -1.0, 0.0))
        if cap_top and r1 > 1e-9:
            mesh.add_tri((0.0, y1, 0.0), p11, p01, (0.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.0, 1.0, 0.0))


def add_y_annulus(
    mesh: TriMesh,
    y0: float,
    y1: float,
    r_inner: float,
    r_outer: float,
    segments: int = 32,
) -> None:
    for i in range(segments):
        a0 = 2.0 * math.pi * i / segments
        a1 = 2.0 * math.pi * (i + 1) / segments
        c0, s0 = math.cos(a0), math.sin(a0)
        c1, s1 = math.cos(a1), math.sin(a1)
        # Outer wall (+normal)
        po00 = (r_outer * c0, y0, r_outer * s0)
        po10 = (r_outer * c1, y0, r_outer * s1)
        po11 = (r_outer * c1, y1, r_outer * s1)
        po01 = (r_outer * c0, y1, r_outer * s0)
        no0 = (c0, 0.0, s0)
        no1 = (c1, 0.0, s1)
        mesh.add_quad(po00, po01, po11, po10, no0, no0, no1, no1)
        # Inner wall (-normal)
        pi00 = (r_inner * c0, y0, r_inner * s0)
        pi10 = (r_inner * c1, y0, r_inner * s1)
        pi11 = (r_inner * c1, y1, r_inner * s1)
        pi01 = (r_inner * c0, y1, r_inner * s0)
        ni0 = (-c0, 0.0, -s0)
        ni1 = (-c1, 0.0, -s1)
        mesh.add_quad(pi00, pi10, pi11, pi01, ni0, ni1, ni1, ni0)
        # Bottom ring (-Y)
        mesh.add_quad(pi00, po00, po10, pi10, (0.0, -1.0, 0.0), (0.0, -1.0, 0.0), (0.0, -1.0, 0.0), (0.0, -1.0, 0.0))
        # Top ring (+Y)
        mesh.add_quad(pi01, pi11, po11, po01, (0.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.0, 1.0, 0.0), (0.0, 1.0, 0.0))


def add_cylinder_along_axis(
    mesh: TriMesh,
    axis: str,
    c0: float,
    c1: float,
    offset_a: float,
    offset_b: float,
    radius: float,
    segments: int = 16,
) -> None:
    def pt(c: float, ang: float, r: float) -> tuple[float, float, float]:
        ca, sa = r * math.cos(ang), r * math.sin(ang)
        if axis == "X":
            return (c, offset_a + ca, offset_b + sa)
        if axis == "Z":
            return (offset_a + ca, offset_b + sa, c)
        return (offset_a + ca, c, offset_b + sa)

    def nrm(ang: float) -> tuple[float, float, float]:
        ca, sa = math.cos(ang), math.sin(ang)
        if axis == "X":
            return (0.0, ca, sa)
        if axis == "Z":
            return (ca, sa, 0.0)
        return (ca, 0.0, sa)

    cap0_n = (-1.0, 0.0, 0.0) if axis == "X" else ((0.0, 0.0, -1.0) if axis == "Z" else (0.0, -1.0, 0.0))
    cap1_n = (1.0, 0.0, 0.0) if axis == "X" else ((0.0, 0.0, 1.0) if axis == "Z" else (0.0, 1.0, 0.0))
    center0 = pt(c0, 0.0, 0.0)
    center1 = pt(c1, 0.0, 0.0)

    for i in range(segments):
        a0 = 2.0 * math.pi * i / segments
        a1 = 2.0 * math.pi * (i + 1) / segments
        p00 = pt(c0, a0, radius)
        p10 = pt(c0, a1, radius)
        p11 = pt(c1, a1, radius)
        p01 = pt(c1, a0, radius)
        n0, n1 = nrm(a0), nrm(a1)
        mesh.add_quad(p00, p10, p11, p01, n0, n1, n1, n0)
        mesh.add_tri(center0, p10, p00, cap0_n, cap0_n, cap0_n)
        mesh.add_tri(center1, p01, p11, cap1_n, cap1_n, cap1_n)


def add_parabolic_dish_z(
    mesh: TriMesh,
    center: tuple[float, float, float],
    radius: float,
    depth: float,
    sign_z: float,
    rings: int = 8,
    segments: int = 24,
) -> None:
    cx, cy, cz = center
    thickness = 0.045
    for ri in range(rings):
        r0 = radius * ri / rings
        r1 = radius * (ri + 1) / rings
        z0 = cz + sign_z * depth * (r0 / radius) ** 2
        z1 = cz + sign_z * depth * (r1 / radius) ** 2
        zb0 = z0 - sign_z * thickness
        zb1 = z1 - sign_z * thickness
        for si in range(segments):
            a0 = 2.0 * math.pi * si / segments
            a1 = 2.0 * math.pi * (si + 1) / segments
            c0, s0 = math.cos(a0), math.sin(a0)
            c1, s1 = math.cos(a1), math.sin(a1)
            f00 = (cx + r0 * c0, cy + r0 * s0, z0)
            f10 = (cx + r0 * c1, cy + r0 * s1, z0)
            f11 = (cx + r1 * c1, cy + r1 * s1, z1)
            f01 = (cx + r1 * c0, cy + r1 * s0, z1)
            b00 = (cx + r0 * c0, cy + r0 * s0, zb0)
            b10 = (cx + r0 * c1, cy + r0 * s1, zb0)
            b11 = (cx + r1 * c1, cy + r1 * s1, zb1)
            b01 = (cx + r1 * c0, cy + r1 * s0, zb1)
            if sign_z > 0:
                mesh.add_quad(f00, f10, f11, f01)
                mesh.add_quad(b00, b01, b11, b10)
            else:
                mesh.add_quad(f00, f01, f11, f10)
                mesh.add_quad(b00, b10, b11, b01)
            if ri == rings - 1:
                mesh.add_quad(f01, f11, b11, b01)


def build_meshes() -> dict[str, tuple[str, TriMesh]]:
    meshes: dict[str, tuple[str, TriMesh]] = {}

    # 1. SCM OuterRing (y = 0.0..0.60, D_outer = 1.83 m -> R = 0.915 m)
    scm_outer = TriMesh()
    add_y_annulus(scm_outer, 0.04, 0.60, 0.775, 0.915, segments=36)
    add_y_annulus(scm_outer, 0.54, 0.60, 0.915, 1.32, segments=36)
    meshes["SCM/OuterRing"] = ("MatScmTitanium", scm_outer)

    # 2. SCM CaptureRing (y = 0.0..0.24, soft-capture LIDS/NDS ring D = 1.27 m -> R = 0.635 m)
    scm_cap = TriMesh()
    add_y_annulus(scm_cap, 0.0, 0.24, 0.565, 0.635, segments=36)
    meshes["SCM/CaptureRing"] = ("MatScmTitanium", scm_cap)

    # 3. SCM GuidePetals (3 LIDS/NDS guide petals at 120 deg intervals down to y = 0.0)
    scm_petals = TriMesh()
    for k in range(3):
        ang = math.radians(k * 120.0 + 30.0)
        ca, sa = math.cos(ang), math.sin(ang)
        tx, tz = -sa, ca
        r_base = 0.60
        r_tip = 0.71
        hw = 0.11
        p_b0 = (r_base * ca - hw * tx, 0.22, r_base * sa - hw * tz)
        p_b1 = (r_base * ca + hw * tx, 0.22, r_base * sa + hw * tz)
        p_t0 = (r_tip * ca - hw * 0.55 * tx, 0.0, r_tip * sa - hw * 0.55 * tz)
        p_t1 = (r_tip * ca + hw * 0.55 * tx, 0.0, r_tip * sa + hw * 0.55 * tz)
        thick = 0.035
        off = (-thick * ca, 0.0, -thick * sa)
        q_b0 = vec_add(p_b0, off)
        q_b1 = vec_add(p_b1, off)
        q_t0 = vec_add(p_t0, off)
        q_t1 = vec_add(p_t1, off)
        scm_petals.add_quad(p_b0, p_b1, p_t1, p_t0)
        scm_petals.add_quad(q_b0, q_t0, q_t1, q_b1)
        scm_petals.add_quad(p_b0, p_t0, q_t0, q_b0)
        scm_petals.add_quad(p_b1, q_b1, q_t1, p_t1)
        scm_petals.add_quad(p_t0, p_t1, q_t1, q_t0)
    meshes["SCM/GuidePetals"] = ("MatScmTitanium", scm_petals)

    # 4. SCM OpticalTarget
    scm_target = TriMesh()
    add_box(scm_target, 0.70, 0.86, 0.03, 0.16, -0.08, 0.08)
    add_box(scm_target, 0.75, 0.81, 0.005, 0.03, -0.02, 0.02)
    meshes["SCM/OpticalTarget"] = ("MatOpticalTarget", scm_target)

    # 5. Aft Shroud Hull (y = 0.60..4.80, D = 4.27 m -> R = 2.135 m)
    aft_hull = TriMesh()
    add_y_frustum(aft_hull, 0.60, 2.135, 4.80, 2.135, segments=40, cap_bottom=True, cap_top=True)
    meshes["AftShroud/Hull"] = ("MatSilverMli", aft_hull)

    # 6. Aft Shroud AxialBays (FGS & axial SI blisters)
    aft_bays = TriMesh()
    for ang_deg in (45.0, 135.0, 225.0, 315.0):
        ang = math.radians(ang_deg)
        cx, cz = 1.96 * math.cos(ang), 1.96 * math.sin(ang)
        add_box(aft_bays, cx - 0.30, cx + 0.30, 0.90, 4.35, cz - 0.30, cz + 0.30)
    meshes["AftShroud/AxialBays"] = ("MatSilverMli", aft_bays)

    # 7. Aft Shroud Gold Kapton Trim
    aft_kapton = TriMesh()
    add_y_frustum(aft_kapton, 0.64, 2.148, 0.80, 2.148, segments=40, cap_bottom=False, cap_top=False)
    add_y_frustum(aft_kapton, 4.62, 2.148, 4.78, 2.148, segments=40, cap_bottom=False, cap_top=False)
    meshes["AftShroud/KaptonTrim"] = ("MatGoldKapton", aft_kapton)

    # 8. SSM Equipment Section (y = 4.80..6.90, 10-bay decagonal bus D = 4.27 m -> R = 2.135 m)
    ssm_bus = TriMesh()
    add_y_frustum(ssm_bus, 4.80, 2.135, 6.90, 2.135, segments=10, cap_bottom=True, cap_top=True, phase=math.pi / 10.0)
    meshes["SSM/EquipmentSection"] = ("MatSilverMli", ssm_bus)

    # 9. SSM BayCovers (gold Kapton thermal bay panels)
    ssm_kapton = TriMesh()
    for bay in (0, 2, 5, 7):
        ang = math.pi / 10.0 + 2.0 * math.pi * (bay + 0.5) / 10.0
        cx, cz = 2.05 * math.cos(ang), 2.05 * math.sin(ang)
        add_box(ssm_kapton, cx - 0.28, cx + 0.28, 5.05, 6.65, cz - 0.28, cz + 0.28)
    meshes["SSM/BayCovers"] = ("MatGoldKapton", ssm_kapton)

    # 10. ForwardShell TaperCollar (y = 6.90..7.20, D 4.27 m -> 3.05 m)
    taper = TriMesh()
    add_y_frustum(taper, 6.90, 2.135, 7.20, 1.525, segments=40, cap_bottom=True, cap_top=False)
    meshes["ForwardShell/TaperCollar"] = ("MatSilverMli", taper)

    # 11. ForwardShell LightShield (y = 7.20..13.20, hollow D_out = 3.05 m, D_in = 2.75 m)
    light_shield = TriMesh()
    add_y_annulus(light_shield, 7.20, 13.20, 1.375, 1.525, segments=40)
    meshes["ForwardShell/LightShield"] = ("MatSilverMli", light_shield)

    # 12. ForwardShell Interior Baffle & Secondary Mirror Housing
    baffle = TriMesh()
    add_y_annulus(baffle, 3.50, 7.20, 1.22, 1.35, segments=32)
    add_y_frustum(baffle, 7.80, 0.34, 8.55, 0.30, segments=24)
    # 4 secondary mirror spider vanes
    add_box(baffle, -1.36, 1.36, 8.05, 8.35, -0.025, 0.025)
    add_box(baffle, -0.025, 0.025, 8.05, 8.35, -1.36, 1.36)
    meshes["ForwardShell/Baffle"] = ("MatBaffleBlack", baffle)

    # 13. ForwardShell PrimaryMirror (2.4 m diameter -> R = 1.20 m at y = 3.40 m)
    mirror = TriMesh()
    add_y_annulus(mirror, 3.30, 3.45, 0.30, 1.20, segments=36)
    meshes["ForwardShell/PrimaryMirror"] = ("MatPrimaryMirror", mirror)

    # 14. ApertureDoor (y = 13.01..13.09, D = 3.05 m -> R = 1.525 m, hinge at [0, 13.05, 1.525])
    door_leaf = TriMesh()
    add_y_frustum(door_leaf, 13.01, 1.525, 13.09, 1.525, segments=40, cap_bottom=True, cap_top=True)
    meshes["ApertureDoor/DoorLeaf"] = ("MatSilverMli", door_leaf)

    door_seal = TriMesh()
    add_y_annulus(door_seal, 13.00, 13.10, 1.46, 1.535, segments=40)
    add_box(door_seal, -0.22, 0.22, 13.01, 13.10, 1.48, 1.57)
    meshes["ApertureDoor/DoorGoldSeal"] = ("MatGoldKapton", door_seal)

    # 15. SolarArrays/Port (-X wing: boom y = 6.20, panel x = -9.35..-2.25 [7.10 m], y = 4.90..7.50 [2.60 m])
    sa_port_boom = TriMesh()
    add_cylinder_along_axis(sa_port_boom, "X", -9.35, -2.05, 6.20, 0.0, 0.055, segments=16)
    meshes["SolarArrays/Port/Boom"] = ("MatScmTitanium", sa_port_boom)

    sa_port_panel = TriMesh()
    add_box(sa_port_panel, -9.35, -2.25, 4.90, 7.50, -0.022, 0.022)
    meshes["SolarArrays/Port/Panel"] = ("MatSolarCellBlue", sa_port_panel)

    sa_port_frame = TriMesh()
    add_box(sa_port_frame, -9.38, -2.22, 4.86, 4.91, -0.030, 0.030)
    add_box(sa_port_frame, -9.38, -2.22, 7.49, 7.54, -0.030, 0.030)
    add_box(sa_port_frame, -9.38, -9.33, 4.86, 7.54, -0.030, 0.030)
    add_box(sa_port_frame, -2.27, -2.22, 4.86, 7.54, -0.030, 0.030)
    meshes["SolarArrays/Port/Frame"] = ("MatScmTitanium", sa_port_frame)

    # 16. SolarArrays/Starboard (+X wing: boom y = 6.20, panel x = 2.25..9.35 [7.10 m], y = 4.90..7.50 [2.60 m])
    sa_stbd_boom = TriMesh()
    add_cylinder_along_axis(sa_stbd_boom, "X", 2.05, 9.35, 6.20, 0.0, 0.055, segments=16)
    meshes["SolarArrays/Starboard/Boom"] = ("MatScmTitanium", sa_stbd_boom)

    sa_stbd_panel = TriMesh()
    add_box(sa_stbd_panel, 2.25, 9.35, 4.90, 7.50, -0.022, 0.022)
    meshes["SolarArrays/Starboard/Panel"] = ("MatSolarCellBlue", sa_stbd_panel)

    sa_stbd_frame = TriMesh()
    add_box(sa_stbd_frame, 2.22, 9.38, 4.86, 4.91, -0.030, 0.030)
    add_box(sa_stbd_frame, 2.22, 9.38, 7.49, 7.54, -0.030, 0.030)
    add_box(sa_stbd_frame, 9.33, 9.38, 4.86, 7.54, -0.030, 0.030)
    add_box(sa_stbd_frame, 2.22, 2.27, 4.86, 7.54, -0.030, 0.030)
    meshes["SolarArrays/Starboard/Frame"] = ("MatScmTitanium", sa_stbd_frame)

    # 17. HGA PlusZ & MinusZ (booms along ±Z at y = 6.10 m, 1.29 m parabolic dishes R = 0.645 m)
    hga_pz_boom = TriMesh()
    add_cylinder_along_axis(hga_pz_boom, "Z", 2.05, 4.10, 0.0, 6.10, 0.045, segments=14)
    meshes["HGA/PlusZ/Boom"] = ("MatScmTitanium", hga_pz_boom)

    hga_pz_dish = TriMesh()
    add_parabolic_dish_z(hga_pz_dish, (0.0, 6.10, 4.15), 0.645, 0.18, +1.0)
    meshes["HGA/PlusZ/Dish"] = ("MatHgaWhite", hga_pz_dish)

    hga_mz_boom = TriMesh()
    add_cylinder_along_axis(hga_mz_boom, "Z", -4.10, -2.05, 0.0, 6.10, 0.045, segments=14)
    meshes["HGA/MinusZ/Boom"] = ("MatScmTitanium", hga_mz_boom)

    hga_mz_dish = TriMesh()
    add_parabolic_dish_z(hga_mz_dish, (0.0, 6.10, -4.15), 0.645, 0.18, -1.0)
    meshes["HGA/MinusZ/Dish"] = ("MatHgaWhite", hga_mz_dish)

    return meshes


def emit_mesh(name: str, mat_name: str, mesh: TriMesh, indent: str) -> str:
    counts = ", ".join(["3"] * (len(mesh.indices) // 3))
    indices = ", ".join(str(i) for i in mesh.indices)
    pts = ", ".join(fmt_vec3(p) for p in mesh.points)
    nrms = ", ".join(fmt_vec3(n) for n in mesh.normals)
    uvs = ", ".join(fmt_vec2(u) for u in mesh.uvs)
    lines = [
        f'{indent}def Mesh "{name}" (',
        f'{indent}    prepend apiSchemas = ["MaterialBindingAPI"]',
        f"{indent})",
        f"{indent}{{",
        f"{indent}    uniform bool doubleSided = 0",
        f"{indent}    int[] faceVertexCounts = [{counts}]",
        f"{indent}    int[] faceVertexIndices = [{indices}]",
        f"{indent}    rel material:binding = </HST/Materials/{mat_name}>",
        f"{indent}    normal3f[] normals = [{nrms}] (",
        f'{indent}        interpolation = "vertex"',
        f"{indent}    )",
        f"{indent}    point3f[] points = [{pts}]",
        f"{indent}    texCoord2f[] primvars:st = [{uvs}] (",
        f'{indent}        interpolation = "vertex"',
        f"{indent}    )",
        f"{indent}}}",
    ]
    return "\n".join(lines)


def emit_material(name: str, diffuse: tuple[float, float, float], metallic: float, roughness: float) -> str:
    return "\n".join(
        [
            f'        def Material "{name}"',
            "        {",
            f"            token outputs:surface.connect = </HST/Materials/{name}/PreviewSurface.outputs:surface>",
            "",
            '            def Shader "PreviewSurface"',
            "            {",
            '                uniform token info:id = "UsdPreviewSurface"',
            f"                color3f inputs:diffuseColor = {fmt_vec3(diffuse)}",
            f"                float inputs:metallic = {fmt_f(metallic)}",
            f"                float inputs:roughness = {fmt_f(roughness)}",
            "                token outputs:surface",
            "            }",
            "        }",
        ]
    )


def generate_usda() -> str:
    meshes = build_meshes()
    materials = [
        ("MatSilverMli", (0.78, 0.80, 0.84), 0.85, 0.28),
        ("MatGoldKapton", (0.85, 0.62, 0.14), 0.88, 0.25),
        ("MatSolarCellBlue", (0.05, 0.12, 0.34), 0.35, 0.18),
        ("MatHgaWhite", (0.90, 0.91, 0.92), 0.05, 0.35),
        ("MatScmTitanium", (0.62, 0.65, 0.69), 0.90, 0.32),
        ("MatBaffleBlack", (0.03, 0.03, 0.035), 0.05, 0.85),
        ("MatPrimaryMirror", (0.92, 0.94, 0.96), 0.98, 0.06),
        ("MatOpticalTarget", (0.92, 0.92, 0.92), 0.10, 0.30),
    ]

    out: list[str] = [
        "#usda 1.0",
        "(",
        '    defaultPrim = "HST"',
        '    doc = """Post-SM4 Hubble Space Telescope (STS-125, May 2009+) generated by vehicles/hst/tools/build_hst_usd.py"""',
        "    metersPerUnit = 1",
        '    upAxis = "Y"',
        ")",
        "",
        'def Xform "HST"',
        "{",
        '    def Scope "Materials"',
        "    {",
    ]
    for m_name, diff, met, rough in materials:
        out.append(emit_material(m_name, diff, met, rough))
    out.append("    }")
    out.append("")

    # /HST/SCM
    out.extend(
        [
            '    def Xform "SCM"',
            "    {",
            '        def Xform "DockingReference"',
            "        {",
            "            double3 xformOp:translate = (0, 0, 0)",
            '            uniform token[] xformOpOrder = ["xformOp:translate"]',
            "        }",
            emit_mesh("OuterRing", *meshes["SCM/OuterRing"], "        "),
            emit_mesh("CaptureRing", *meshes["SCM/CaptureRing"], "        "),
            emit_mesh("GuidePetals", *meshes["SCM/GuidePetals"], "        "),
            emit_mesh("OpticalTarget", *meshes["SCM/OpticalTarget"], "        "),
            "    }",
            "",
        ]
    )

    # /HST/AftShroud
    out.extend(
        [
            '    def Xform "AftShroud"',
            "    {",
            emit_mesh("Hull", *meshes["AftShroud/Hull"], "        "),
            emit_mesh("AxialBays", *meshes["AftShroud/AxialBays"], "        "),
            emit_mesh("KaptonTrim", *meshes["AftShroud/KaptonTrim"], "        "),
            "    }",
            "",
        ]
    )

    # /HST/SSM
    out.extend(
        [
            '    def Xform "SSM"',
            "    {",
            emit_mesh("EquipmentSection", *meshes["SSM/EquipmentSection"], "        "),
            emit_mesh("BayCovers", *meshes["SSM/BayCovers"], "        "),
            "    }",
            "",
        ]
    )

    # /HST/ForwardShell
    out.extend(
        [
            '    def Xform "ForwardShell"',
            "    {",
            emit_mesh("TaperCollar", *meshes["ForwardShell/TaperCollar"], "        "),
            emit_mesh("LightShield", *meshes["ForwardShell/LightShield"], "        "),
            emit_mesh("Baffle", *meshes["ForwardShell/Baffle"], "        "),
            emit_mesh("PrimaryMirror", *meshes["ForwardShell/PrimaryMirror"], "        "),
            "    }",
            "",
        ]
    )

    # /HST/ApertureDoor
    out.extend(
        [
            '    def Xform "ApertureDoor"',
            "    {",
            "        double3 xformOp:translate:pivot = (0, 13.05, 1.525)",
            "        float xformOp:rotateX:hinge = 0",
            '        uniform token[] xformOpOrder = ["xformOp:translate:pivot", "xformOp:rotateX:hinge", "!invert!xformOp:translate:pivot"]',
            emit_mesh("DoorLeaf", *meshes["ApertureDoor/DoorLeaf"], "        "),
            emit_mesh("DoorGoldSeal", *meshes["ApertureDoor/DoorGoldSeal"], "        "),
            "    }",
            "",
        ]
    )

    # /HST/SolarArrays
    out.extend(
        [
            '    def Xform "SolarArrays"',
            "    {",
            '        def Xform "Port"',
            "        {",
            "            double3 xformOp:translate:pivot = (-2.25, 6.2, 0)",
            "            float xformOp:rotateX:sada = 0",
            '            uniform token[] xformOpOrder = ["xformOp:translate:pivot", "xformOp:rotateX:sada", "!invert!xformOp:translate:pivot"]',
            emit_mesh("Boom", *meshes["SolarArrays/Port/Boom"], "            "),
            emit_mesh("Panel", *meshes["SolarArrays/Port/Panel"], "            "),
            emit_mesh("Frame", *meshes["SolarArrays/Port/Frame"], "            "),
            "        }",
            '        def Xform "Starboard"',
            "        {",
            "            double3 xformOp:translate:pivot = (2.25, 6.2, 0)",
            "            float xformOp:rotateX:sada = 0",
            '            uniform token[] xformOpOrder = ["xformOp:translate:pivot", "xformOp:rotateX:sada", "!invert!xformOp:translate:pivot"]',
            emit_mesh("Boom", *meshes["SolarArrays/Starboard/Boom"], "            "),
            emit_mesh("Panel", *meshes["SolarArrays/Starboard/Panel"], "            "),
            emit_mesh("Frame", *meshes["SolarArrays/Starboard/Frame"], "            "),
            "        }",
            "    }",
            "",
        ]
    )

    # /HST/HGA
    out.extend(
        [
            '    def Xform "HGA"',
            "    {",
            '        def Xform "PlusZ"',
            "        {",
            emit_mesh("Boom", *meshes["HGA/PlusZ/Boom"], "            "),
            emit_mesh("Dish", *meshes["HGA/PlusZ/Dish"], "            "),
            "        }",
            '        def Xform "MinusZ"',
            "        {",
            emit_mesh("Boom", *meshes["HGA/MinusZ/Boom"], "            "),
            emit_mesh("Dish", *meshes["HGA/MinusZ/Dish"], "            "),
            "        }",
            "    }",
            "}",
            "",
        ]
    )
    return "\n".join(out)


def main() -> None:
    OUT_USDA.parent.mkdir(parents=True, exist_ok=True)
    OUT_USDA.write_text(generate_usda(), encoding="utf-8")
    print(f"Wrote {OUT_USDA}")


if __name__ == "__main__":
    main()

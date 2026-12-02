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
from typing import Callable

ROOT = Path(__file__).resolve().parent.parent
OUT_USDA = ROOT / "assets" / "hst_sm4.usda"

Vec3 = tuple[float, float, float]
Vec2 = tuple[float, float]


def fmt_f(val: float) -> str:
    if abs(val) < 1e-8:
        val = 0.0
    s = f"{val:.5f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def fmt_vec3(v: Vec3) -> str:
    return f"({fmt_f(v[0])}, {fmt_f(v[1])}, {fmt_f(v[2])})"


def fmt_vec2(v: Vec2) -> str:
    return f"({fmt_f(v[0])}, {fmt_f(v[1])})"


def vec_sub(a: Vec3, b: Vec3) -> Vec3:
    return (a[0] - b[0], a[1] - b[1], a[2] - b[2])


def vec_add(a: Vec3, b: Vec3) -> Vec3:
    return (a[0] + b[0], a[1] + b[1], a[2] + b[2])


def vec_scale(a: Vec3, s: float) -> Vec3:
    return (a[0] * s, a[1] * s, a[2] * s)


def vec_cross(a: Vec3, b: Vec3) -> Vec3:
    return (
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    )


def vec_dot(a: Vec3, b: Vec3) -> float:
    return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]


def vec_norm(v: Vec3) -> Vec3:
    m = math.sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if m < 1e-12:
        return (0.0, 1.0, 0.0)
    return (v[0] / m, v[1] / m, v[2] / m)


class TriMesh:
    """Indexed triangulated mesh accumulator with per-vertex normals and UVs."""

    def __init__(self) -> None:
        self.points: list[Vec3] = []
        self.normals: list[Vec3] = []
        self.uvs: list[Vec2] = []
        self.indices: list[int] = []

    def add_vertex(self, p: Vec3, n: Vec3, uv: Vec2 = (0.0, 0.0)) -> int:
        idx = len(self.points)
        self.points.append(p)
        self.normals.append(vec_norm(n))
        self.uvs.append(uv)
        return idx

    def add_tri_indices(self, i0: int, i1: int, i2: int) -> None:
        self.indices.extend((i0, i1, i2))

    def add_quad_indices(self, i0: int, i1: int, i2: int, i3: int) -> None:
        self.indices.extend((i0, i1, i2, i0, i2, i3))

    def add_tri(
        self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        n0: Vec3 | None = None,
        n1: Vec3 | None = None,
        n2: Vec3 | None = None,
        uv0: Vec2 = (0.0, 0.0),
        uv1: Vec2 = (1.0, 0.0),
        uv2: Vec2 = (1.0, 1.0),
    ) -> None:
        fn = vec_norm(vec_cross(vec_sub(p1, p0), vec_sub(p2, p0)))
        i0 = self.add_vertex(p0, n0 or fn, uv0)
        i1 = self.add_vertex(p1, n1 or fn, uv1)
        i2 = self.add_vertex(p2, n2 or fn, uv2)
        self.add_tri_indices(i0, i1, i2)

    def add_quad(
        self,
        p0: Vec3,
        p1: Vec3,
        p2: Vec3,
        p3: Vec3,
        n0: Vec3 | None = None,
        n1: Vec3 | None = None,
        n2: Vec3 | None = None,
        n3: Vec3 | None = None,
    ) -> None:
        fn = vec_norm(vec_cross(vec_sub(p1, p0), vec_sub(p2, p0)))
        i0 = self.add_vertex(p0, n0 or fn, (0.0, 0.0))
        i1 = self.add_vertex(p1, n1 or fn, (1.0, 0.0))
        i2 = self.add_vertex(p2, n2 or fn, (1.0, 1.0))
        i3 = self.add_vertex(p3, n3 or fn, (0.0, 1.0))
        self.add_quad_indices(i0, i1, i2, i3)

    def tri_count(self) -> int:
        return len(self.indices) // 3


def add_surface_grid(
    mesh: TriMesh,
    pts: list[list[Vec3]],
    nrms: list[list[Vec3]],
    uvs: list[list[Vec2]],
    flip_winding: bool = False,
) -> None:
    """Adds a shared-vertex grid (nv rows x nu cols) with clean triangle winding."""
    nv = len(pts)
    nu = len(pts[0])
    v_idx: list[list[int]] = []
    for j in range(nv):
        row: list[int] = []
        for i in range(nu):
            row.append(mesh.add_vertex(pts[j][i], nrms[j][i], uvs[j][i]))
        v_idx.append(row)
    for j in range(nv - 1):
        for i in range(nu - 1):
            a = v_idx[j][i]
            b = v_idx[j + 1][i]
            c = v_idx[j + 1][i + 1]
            d = v_idx[j][i + 1]
            if flip_winding:
                mesh.add_quad_indices(a, d, c, b)
            else:
                mesh.add_quad_indices(a, b, c, d)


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


def add_oriented_box(
    mesh: TriMesh,
    center: Vec3,
    axis_u: Vec3,
    axis_v: Vec3,
    axis_w: Vec3,
    hu: float,
    hv: float,
    hw: float,
) -> None:
    """Adds a right-handed oriented box given orthonormal basis (u, v, w) and half-extents."""
    nu, nv, nw = vec_norm(axis_u), vec_norm(axis_v), vec_norm(axis_w)
    if vec_dot(vec_cross(nu, nv), nw) < 0.0:
        nw = vec_scale(nw, -1.0)
    u = vec_scale(nu, hu)
    v = vec_scale(nv, hv)
    w = vec_scale(nw, hw)

    def corner(su: float, sv: float, sw: float) -> Vec3:
        return vec_add(
            center,
            vec_add(vec_scale(u, su), vec_add(vec_scale(v, sv), vec_scale(w, sw))),
        )

    c = [
        corner(-1, -1, -1),  # 0
        corner(+1, -1, -1),  # 1
        corner(+1, +1, -1),  # 2
        corner(-1, +1, -1),  # 3
        corner(-1, -1, +1),  # 4
        corner(+1, -1, +1),  # 5
        corner(+1, +1, +1),  # 6
        corner(-1, +1, +1),  # 7
    ]
    faces = [
        (0, 3, 2, 1, vec_scale(nw, -1.0)),
        (4, 5, 6, 7, nw),
        (0, 1, 5, 4, vec_scale(nv, -1.0)),
        (2, 3, 7, 6, nv),
        (0, 4, 7, 3, vec_scale(nu, -1.0)),
        (1, 2, 6, 5, nu),
    ]
    for a, b, d, e, n in faces:
        mesh.add_quad(c[a], c[b], c[d], c[e], n, n, n, n)


def add_prism_extrusion_y(
    mesh: TriMesh,
    poly_xz: list[Vec2],
    y0: float,
    y1: float,
    bevel: float = 0.0,
) -> None:
    """Extrudes a CCW polygon in XZ along Y from y0 to y1 with optional chamfer."""
    n = len(poly_xz)
    if bevel <= 1e-6:
        bot = [mesh.add_vertex((x, y0, z), (0.0, -1.0, 0.0)) for x, z in poly_xz]
        top = [mesh.add_vertex((x, y1, z), (0.0, 1.0, 0.0)) for x, z in poly_xz]
        for i in range(1, n - 1):
            mesh.add_tri_indices(bot[0], bot[i + 1], bot[i])
            mesh.add_tri_indices(top[0], top[i], top[i + 1])
        for i in range(n):
            j = (i + 1) % n
            x0, z0 = poly_xz[i]
            x1, z1 = poly_xz[j]
            dx, dz = x1 - x0, z1 - z0
            # In XZ plane, CCW edge (dx, dz) has outward normal (dz, 0, -dx)
            en = vec_norm((dz, 0.0, -dx))
            mesh.add_quad((x0, y0, z0), (x0, y1, z0), (x1, y1, z1), (x1, y0, z1), en, en, en, en)
        return
    # With chamfered top & bottom edges
    cx = sum(x for x, _ in poly_xz) / n
    cz = sum(z for _, z in poly_xz) / n
    inset = []
    for x, z in poly_xz:
        vx, vz = x - cx, z - cz
        m = math.hypot(vx, vz)
        s = max(0.0, (m - bevel) / m) if m > 1e-6 else 1.0
        inset.append((cx + vx * s, cz + vz * s))
    yb, yt = y0 + bevel, y1 - bevel
    bot = [mesh.add_vertex((x, y0, z), (0.0, -1.0, 0.0)) for x, z in inset]
    top = [mesh.add_vertex((x, y1, z), (0.0, 1.0, 0.0)) for x, z in inset]
    for i in range(1, n - 1):
        mesh.add_tri_indices(bot[0], bot[i + 1], bot[i])
        mesh.add_tri_indices(top[0], top[i], top[i + 1])
    for i in range(n):
        j = (i + 1) % n
        ox0, oz0 = poly_xz[i]
        ox1, oz1 = poly_xz[j]
        ix0, iz0 = inset[i]
        ix1, iz1 = inset[j]
        mesh.add_quad((ix0, y0, iz0), (ox0, yb, oz0), (ox1, yb, oz1), (ix1, y0, iz1))
        mesh.add_quad((ox0, yb, oz0), (ox0, yt, oz0), (ox1, yt, oz1), (ox1, yb, oz1))
        mesh.add_quad((ox0, yt, oz0), (ix0, y1, iz0), (ix1, y1, iz1), (ox1, yt, oz1))


def add_prism_extrusion_z(
    mesh: TriMesh,
    poly_xy: list[Vec2],
    z0: float,
    z1: float,
) -> None:
    """Extrudes a CCW polygon in XY along Z from z0 to z1."""
    n = len(poly_xy)
    back = [mesh.add_vertex((x, y, z0), (0.0, 0.0, -1.0)) for x, y in poly_xy]
    front = [mesh.add_vertex((x, y, z1), (0.0, 0.0, 1.0)) for x, y in poly_xy]
    for i in range(1, n - 1):
        mesh.add_tri_indices(back[0], back[i + 1], back[i])
        mesh.add_tri_indices(front[0], front[i], front[i + 1])
    for i in range(n):
        j = (i + 1) % n
        x0, y0 = poly_xy[i]
        x1, y1 = poly_xy[j]
        dx, dy = x1 - x0, y1 - y0
        en = vec_norm((dy, -dx, 0.0))
        mesh.add_quad((x0, y0, z0), (x1, y1, z0), (x1, y1, z1), (x0, y0, z1), en, en, en, en)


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
    flat_sides: bool = False,
) -> None:
    dy = y1 - y0
    dr = r0 - r1
    slope_len = math.hypot(dy, dr)
    ny_slope = dr / slope_len if slope_len > 1e-12 else 0.0
    nr_slope = dy / slope_len if slope_len > 1e-12 else 1.0
    if flat_sides:
        for i in range(segments):
            a0 = phase + 2.0 * math.pi * i / segments
            a1 = phase + 2.0 * math.pi * (i + 1) / segments
            c0, s0 = math.cos(a0), math.sin(a0)
            c1, s1 = math.cos(a1), math.sin(a1)
            cm, sm = math.cos(0.5 * (a0 + a1)), math.sin(0.5 * (a0 + a1))
            n_mid = (nr_slope * cm, ny_slope, nr_slope * sm)
            p00 = (r0 * c0, y0, r0 * s0)
            p10 = (r0 * c1, y0, r0 * s1)
            p11 = (r1 * c1, y1, r1 * s1)
            p01 = (r1 * c0, y1, r1 * s0)
            mesh.add_quad(p00, p01, p11, p10, n_mid, n_mid, n_mid, n_mid)
    else:
        pts: list[list[Vec3]] = [[], []]
        nrms: list[list[Vec3]] = [[], []]
        uvs: list[list[Vec2]] = [[], []]
        for i in range(segments + 1):
            ang = phase + 2.0 * math.pi * (i % segments) / segments
            ca, sa = math.cos(ang), math.sin(ang)
            n = (nr_slope * ca, ny_slope, nr_slope * sa)
            u = i / segments
            pts[0].append((r0 * ca, y0, r0 * sa))
            pts[1].append((r1 * ca, y1, r1 * sa))
            nrms[0].append(n)
            nrms[1].append(n)
            uvs[0].append((u, 0.0))
            uvs[1].append((u, 1.0))
        add_surface_grid(mesh, pts, nrms, uvs)

    if cap_bottom and r0 > 1e-9:
        c_bot = mesh.add_vertex((0.0, y0, 0.0), (0.0, -1.0, 0.0), (0.5, 0.5))
        ring = [
            mesh.add_vertex(
                (r0 * math.cos(phase + 2.0 * math.pi * (i % segments) / segments), y0, r0 * math.sin(phase + 2.0 * math.pi * (i % segments) / segments)),
                (0.0, -1.0, 0.0),
                (0.5, 0.5),
            )
            for i in range(segments + 1)
        ]
        for i in range(segments):
            mesh.add_tri_indices(c_bot, ring[i], ring[i + 1])

    if cap_top and r1 > 1e-9:
        c_top = mesh.add_vertex((0.0, y1, 0.0), (0.0, 1.0, 0.0), (0.5, 0.5))
        ring = [
            mesh.add_vertex(
                (r1 * math.cos(phase + 2.0 * math.pi * (i % segments) / segments), y1, r1 * math.sin(phase + 2.0 * math.pi * (i % segments) / segments)),
                (0.0, 1.0, 0.0),
                (0.5, 0.5),
            )
            for i in range(segments + 1)
        ]
        for i in range(segments):
            mesh.add_tri_indices(c_top, ring[i + 1], ring[i])


def add_y_revolved_profile(
    mesh: TriMesh,
    profile: list[Vec2],
    segments: int = 48,
    closed_loop: bool = True,
) -> None:
    """Revolves a 2D (r, y) profile around +Y. CCW profile in (r, y) produces outward normals."""
    m = len(profile)
    count = m if closed_loop else m - 1
    for k in range(count):
        r0, y0 = profile[k]
        r1, y1 = profile[(k + 1) % m]
        dy = y1 - y0
        dr = r1 - r0
        seg_len = math.hypot(dy, dr)
        if seg_len < 1e-9:
            continue
        # Outward normal for segment (r0,y0)->(r1,y1) in (r, y) CCW: (+dy, -dr)
        nr = dy / seg_len
        ny = -dr / seg_len
        pts: list[list[Vec3]] = [[], []]
        nrms: list[list[Vec3]] = [[], []]
        uvs: list[list[Vec2]] = [[], []]
        for i in range(segments + 1):
            ang = 2.0 * math.pi * (i % segments) / segments
            ca, sa = math.cos(ang), math.sin(ang)
            n = (nr * ca, ny, nr * sa)
            u = i / segments
            pts[0].append((r0 * ca, y0, r0 * sa))
            pts[1].append((r1 * ca, y1, r1 * sa))
            nrms[0].append(n)
            nrms[1].append(n)
            uvs[0].append((u, k / count))
            uvs[1].append((u, (k + 1) / count))
        add_surface_grid(mesh, pts, nrms, uvs)


def add_y_annulus(
    mesh: TriMesh,
    y0: float,
    y1: float,
    r_inner: float,
    r_outer: float,
    segments: int = 36,
) -> None:
    add_y_revolved_profile(
        mesh,
        [(r_outer, y0), (r_outer, y1), (r_inner, y1), (r_inner, y0)],
        segments=segments,
        closed_loop=True,
    )


def add_tube_between(
    mesh: TriMesh,
    p0: Vec3,
    p1: Vec3,
    radius: float,
    segments: int = 12,
    cap: bool = True,
) -> None:
    """Adds a closed cylinder between arbitrary 3D endpoints p0 -> p1."""
    axis = vec_sub(p1, p0)
    length = math.sqrt(vec_dot(axis, axis))
    if length < 1e-8:
        return
    w = vec_scale(axis, 1.0 / length)
    ref = (0.0, 1.0, 0.0) if abs(w[1]) < 0.9 else (1.0, 0.0, 0.0)
    u = vec_norm(vec_cross(ref, w))
    v = vec_cross(w, u)
    pts: list[list[Vec3]] = [[], []]
    nrms: list[list[Vec3]] = [[], []]
    uvs: list[list[Vec2]] = [[], []]
    for i in range(segments + 1):
        ang = 2.0 * math.pi * (i % segments) / segments
        ca, sa = math.cos(ang), math.sin(ang)
        n = vec_add(vec_scale(u, ca), vec_scale(v, sa))
        off = vec_scale(n, radius)
        pts[0].append(vec_add(p0, off))
        pts[1].append(vec_add(p1, off))
        nrms[0].append(n)
        nrms[1].append(n)
        uvs[0].append((i / segments, 0.0))
        uvs[1].append((i / segments, 1.0))
    # Check orientation: (pts[1][0]-pts[0][0]) x (pts[0][1]-pts[0][0]) = w x (-v?) -> check dot with n
    # w x u = v, so at i=0, p(i+1)-p(i) ~ +v, and p(j+1)-p(j) = +w.
    # add_surface_grid does (b - a) x (c - a) = w x (+v) = -u = -n! So flip_winding=True gives +n.
    add_surface_grid(mesh, pts, nrms, uvs, flip_winding=True)
    if cap:
        n0 = vec_scale(w, -1.0)
        n1 = w
        c0 = mesh.add_vertex(p0, n0)
        c1 = mesh.add_vertex(p1, n1)
        r0 = [mesh.add_vertex(pts[0][i], n0) for i in range(segments + 1)]
        r1 = [mesh.add_vertex(pts[1][i], n1) for i in range(segments + 1)]
        for i in range(segments):
            mesh.add_tri_indices(c0, r0[i + 1], r0[i])
            mesh.add_tri_indices(c1, r1[i], r1[i + 1])


def add_quilted_cylinder(
    mesh: TriMesh,
    y0: float,
    y1: float,
    r0: float,
    r1: float,
    segs_u: int,
    segs_v: int,
    offset_fn: Callable[[float, float], float],
    y_top_fn: Callable[[float], float] | None = None,
    flip_winding: bool = False,
    cap_bottom: bool = False,
    cap_top: bool = False,
) -> None:
    """Adds a cylindrical/tapered shell displaced by offset_fn(theta, y) with finite-diff normals."""
    eps_t = 0.015
    eps_y = 0.015
    pts: list[list[Vec3]] = []
    nrms: list[list[Vec3]] = []
    uvs: list[list[Vec2]] = []

    def eval_pt(theta: float, v_frac: float) -> Vec3:
        yt = y_top_fn(theta) if y_top_fn is not None else y1
        y = y0 + (yt - y0) * v_frac
        r_base = r0 + (r1 - r0) * v_frac
        r = r_base + offset_fn(theta, y)
        return (r * math.cos(theta), y, r * math.sin(theta))

    for j in range(segs_v + 1):
        vf = j / segs_v
        row_p: list[Vec3] = []
        row_n: list[Vec3] = []
        row_uv: list[Vec2] = []
        for i in range(segs_u + 1):
            theta = 2.0 * math.pi * (i % segs_u) / segs_u
            p = eval_pt(theta, vf)
            pt_p = eval_pt(theta + eps_t, vf)
            pt_m = eval_pt(theta - eps_t, vf)
            vf_p = min(1.0, vf + eps_y / max(0.2, y1 - y0))
            vf_m = max(0.0, vf - eps_y / max(0.2, y1 - y0))
            py_p = eval_pt(theta, vf_p)
            py_m = eval_pt(theta, vf_m)
            dp_t = vec_sub(pt_p, pt_m)
            dp_y = vec_sub(py_p, py_m)
            n = vec_norm(vec_cross(dp_y, dp_t))
            if flip_winding:
                n = vec_scale(n, -1.0)
            row_p.append(p)
            row_n.append(n)
            row_uv.append((i / segs_u, vf))
        pts.append(row_p)
        nrms.append(row_n)
        uvs.append(row_uv)

    add_surface_grid(mesh, pts, nrms, uvs, flip_winding=flip_winding)

    if cap_bottom:
        c_bot = mesh.add_vertex((0.0, y0, 0.0), (0.0, -1.0, 0.0), (0.5, 0.5))
        ring = [mesh.add_vertex(pts[0][i], (0.0, -1.0, 0.0)) for i in range(segs_u + 1)]
        for i in range(segs_u):
            mesh.add_tri_indices(c_bot, ring[i], ring[i + 1])
    if cap_top:
        yt_c = y_top_fn(0.0) if y_top_fn is not None else y1
        c_top = mesh.add_vertex((0.0, yt_c, 0.0), (0.0, 1.0, 0.0), (0.5, 0.5))
        ring = [mesh.add_vertex(pts[-1][i], (0.0, 1.0, 0.0)) for i in range(segs_u + 1)]
        for i in range(segs_u):
            mesh.add_tri_indices(c_top, ring[i + 1], ring[i])


def nobl_offset(
    theta: float, y: float, y0: float, y1: float, n_u: int = 12, n_v: int = 6, amp: float = 0.008
) -> float:
    """Quilted pillowed NOBL blanket offset with crisp seam troughs and subtle crinkle."""
    u = ((theta / (2.0 * math.pi)) % 1.0) * n_u
    v = max(0.0, min(1.0, (y - y0) / max(1e-4, y1 - y0))) * n_v
    fu = u - math.floor(u)
    fv = v - math.floor(v)
    su = abs(math.sin(math.pi * fu)) ** 0.65
    sv = abs(math.sin(math.pi * fv)) ** 0.65
    crinkle = 0.22 * math.sin(theta * 17.0 + y * 9.0) * math.cos(theta * 11.0 - y * 13.0)
    return amp * su * sv * (1.0 + crinkle)


def kapton_offset(theta: float, y: float, amp: float = 0.0045) -> float:
    """High-frequency crinkled amber-gold Kapton MLI blanket displacement."""
    return amp * (
        0.55 * math.sin(theta * 23.0 + y * 29.0)
        + 0.30 * math.cos(theta * 37.0 - y * 19.0)
        + 0.15 * math.sin(theta * 53.0 + y * 41.0)
    )


def add_curved_sector_door(
    mesh: TriMesh,
    ang_center_deg: float,
    half_ang_deg: float,
    y0: float,
    y1: float,
    r_inner: float,
    r_outer: float,
    segs_u: int = 8,
    segs_v: int = 10,
    quilt_amp: float = 0.005,
) -> None:
    """Builds a closed curved cylindrical sector door on the Aft Shroud."""
    a0 = math.radians(ang_center_deg - half_ang_deg)
    a1 = math.radians(ang_center_deg + half_ang_deg)
    da = a1 - a0
    dy = y1 - y0

    def outer_r(u_f: float, v_f: float) -> float:
        su = abs(math.sin(math.pi * u_f)) ** 0.65
        sv = abs(math.sin(math.pi * v_f)) ** 0.65
        bevel = min(1.0, min(u_f, 1.0 - u_f) * 8.0, min(v_f, 1.0 - v_f) * 12.0)
        return r_inner + (r_outer - r_inner) * bevel + quilt_amp * su * sv

    pts: list[list[Vec3]] = []
    nrms: list[list[Vec3]] = []
    uvs: list[list[Vec2]] = []
    eps = 0.02
    for j in range(segs_v + 1):
        vf = j / segs_v
        y = y0 + dy * vf
        row_p: list[Vec3] = []
        row_n: list[Vec3] = []
        row_uv: list[Vec2] = []
        for i in range(segs_u + 1):
            uf = i / segs_u
            ang = a0 + da * uf
            r = outer_r(uf, vf)
            p = (r * math.cos(ang), y, r * math.sin(ang))
            # Finite-diff normal
            uf_p, uf_m = min(1.0, uf + eps), max(0.0, uf - eps)
            vf_p, vf_m = min(1.0, vf + eps), max(0.0, vf - eps)
            ang_p, ang_m = a0 + da * uf_p, a0 + da * uf_m
            rp, rm = outer_r(uf_p, vf), outer_r(uf_m, vf)
            pu = (rp * math.cos(ang_p) - rm * math.cos(ang_m), 0.0, rp * math.sin(ang_p) - rm * math.sin(ang_m))
            ryp, rym = outer_r(uf, vf_p), outer_r(uf, vf_m)
            pv = ((ryp - rym) * math.cos(ang), (vf_p - vf_m) * dy, (ryp - rym) * math.sin(ang))
            n = vec_norm(vec_cross(pv, pu))
            row_p.append(p)
            row_n.append(n)
            row_uv.append((uf, vf))
        pts.append(row_p)
        nrms.append(row_n)
        uvs.append(row_uv)
    add_surface_grid(mesh, pts, nrms, uvs)

    # Close back/side edges at r_inner
    for i in range(segs_u):
        p0, p1 = pts[0][i], pts[0][i + 1]
        q0 = (r_inner * math.cos(a0 + da * (i / segs_u)), y0, r_inner * math.sin(a0 + da * (i / segs_u)))
        q1 = (r_inner * math.cos(a0 + da * ((i + 1) / segs_u)), y0, r_inner * math.sin(a0 + da * ((i + 1) / segs_u)))
        mesh.add_quad(q0, p0, p1, q1)
        p0t, p1t = pts[-1][i], pts[-1][i + 1]
        q0t = (r_inner * math.cos(a0 + da * (i / segs_u)), y1, r_inner * math.sin(a0 + da * (i / segs_u)))
        q1t = (r_inner * math.cos(a0 + da * ((i + 1) / segs_u)), y1, r_inner * math.sin(a0 + da * ((i + 1) / segs_u)))
        mesh.add_quad(p0t, q0t, q1t, p1t)


def add_parabolic_dish_z(
    mesh: TriMesh,
    center: Vec3,
    radius: float,
    depth: float,
    sign_z: float,
    rings: int = 12,
    segments: int = 36,
) -> None:
    """Smooth analytical-normal parabolic reflector dish along ±Z with rolled rim."""
    cx, cy, cz = center
    thickness = 0.026
    slope_k = 2.0 * depth / (radius * radius)

    # Front concave reflector surface (facing sign_z)
    f_pts: list[list[Vec3]] = []
    f_nrms: list[list[Vec3]] = []
    f_uvs: list[list[Vec2]] = []
    b_pts: list[list[Vec3]] = []
    b_nrms: list[list[Vec3]] = []

    for ri in range(rings + 1):
        r = radius * ri / rings
        zf = cz + sign_z * depth * (r / radius) ** 2
        zb = zf - sign_z * thickness
        row_fp, row_fn, row_uv = [], [], []
        row_bp, row_bn = [], []
        for si in range(segments + 1):
            a = 2.0 * math.pi * (si % segments) / segments
            ca, sa = math.cos(a), math.sin(a)
            row_fp.append((cx + r * ca, cy + r * sa, zf))
            row_bp.append((cx + r * ca, cy + r * sa, zb))
            # Paraboloid z(r) = cz + sign_z * (depth/R^2) * r^2 -> gradient (-sign_z * slope_k * r * ca, -sign_z * slope_k * r * sa, sign_z)
            nf = vec_norm((-sign_z * slope_k * r * ca, -sign_z * slope_k * r * sa, sign_z))
            row_fn.append(nf)
            row_bn.append(vec_scale(nf, -1.0))
            row_uv.append((0.5 + 0.5 * (r / radius) * ca, 0.5 + 0.5 * (r / radius) * sa))
        f_pts.append(row_fp)
        f_nrms.append(row_fn)
        f_uvs.append(row_uv)
        b_pts.append(row_bp)
        b_nrms.append(row_bn)

    # For sign_z > 0: (b-a) is +r, (c-a) is +theta -> (+r) x (+theta) = +Z? Wait:
    # At theta=0: +r=(1,0,0), +theta=(0,1,0) -> +r x +theta = +Z!
    add_surface_grid(mesh, f_pts, f_nrms, f_uvs, flip_winding=(sign_z < 0))
    add_surface_grid(mesh, b_pts, b_nrms, f_uvs, flip_winding=(sign_z > 0))

    # Rolled rim lip
    for si in range(segments):
        fp0, fp1 = f_pts[-1][si], f_pts[-1][si + 1]
        bp0, bp1 = b_pts[-1][si], b_pts[-1][si + 1]
        a_mid = 2.0 * math.pi * (si + 0.5) / segments
        rn = (math.cos(a_mid), math.sin(a_mid), 0.0)
        if sign_z > 0:
            mesh.add_quad(bp0, bp1, fp1, fp0, rn, rn, rn, rn)
        else:
            mesh.add_quad(fp0, fp1, bp1, bp0, rn, rn, rn, rn)

    # 6 rear radial stiffener ribs
    z_hub = cz - sign_z * (thickness + 0.04)
    for k in range(6):
        a = 2.0 * math.pi * k / 6.0
        p0 = (cx + 0.10 * math.cos(a), cy + 0.10 * math.sin(a), z_hub)
        p1 = (
            cx + (radius * 0.85) * math.cos(a),
            cy + (radius * 0.85) * math.sin(a),
            cz + sign_z * depth * (0.85**2) - sign_z * thickness * 1.1,
        )
        add_tube_between(mesh, p0, p1, 0.016, segments=6, cap=True)


def add_oriented_tri(
    mesh: TriMesh,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    expected_n: Vec3,
) -> None:
    """Adds a triangle oriented so its geometric normal agrees with expected_n."""
    fn = vec_cross(vec_sub(p1, p0), vec_sub(p2, p0))
    if vec_dot(fn, expected_n) >= 0.0:
        mesh.add_tri(p0, p1, p2)
    else:
        mesh.add_tri(p0, p2, p1)


def add_oriented_quad(
    mesh: TriMesh,
    p0: Vec3,
    p1: Vec3,
    p2: Vec3,
    p3: Vec3,
    expected_n: Vec3,
) -> None:
    """Adds a quad oriented so its geometric normal agrees with expected_n."""
    fn = vec_cross(vec_sub(p1, p0), vec_sub(p2, p0))
    if vec_dot(fn, expected_n) >= 0.0:
        mesh.add_quad(p0, p1, p2, p3)
    else:
        mesh.add_quad(p0, p3, p2, p1)


def add_disk_y(
    mesh: TriMesh,
    center: Vec3,
    radius: float,
    y_bot: float,
    y_top: float,
    segments: int = 24,
) -> None:
    """Adds a vertical-axis cylindrical disk centered at (center[0], _, center[2])."""
    cx, _, cz = center
    c_bot = mesh.add_vertex((cx, y_bot, cz), (0.0, -1.0, 0.0), (0.5, 0.5))
    c_top = mesh.add_vertex((cx, y_top, cz), (0.0, 1.0, 0.0), (0.5, 0.5))
    bot_ring = []
    top_ring = []
    for i in range(segments + 1):
        a = 2.0 * math.pi * (i % segments) / segments
        ca, sa = math.cos(a), math.sin(a)
        bot_ring.append(mesh.add_vertex((cx + radius * ca, y_bot, cz + radius * sa), (0.0, -1.0, 0.0)))
        top_ring.append(mesh.add_vertex((cx + radius * ca, y_top, cz + radius * sa), (0.0, 1.0, 0.0)))
    for i in range(segments):
        mesh.add_tri_indices(c_bot, bot_ring[i], bot_ring[i + 1])
        mesh.add_tri_indices(c_top, top_ring[i + 1], top_ring[i])
        a0 = 2.0 * math.pi * i / segments
        a1 = 2.0 * math.pi * (i + 1) / segments
        ca0, sa0 = math.cos(a0), math.sin(a0)
        ca1, sa1 = math.cos(a1), math.sin(a1)
        cm, sm = math.cos(0.5 * (a0 + a1)), math.sin(0.5 * (a0 + a1))
        n_side = (cm, 0.0, sm)
        p0b = (cx + radius * ca0, y_bot, cz + radius * sa0)
        p1b = (cx + radius * ca1, y_bot, cz + radius * sa1)
        p1t = (cx + radius * ca1, y_top, cz + radius * sa1)
        p0t = (cx + radius * ca0, y_top, cz + radius * sa0)
        mesh.add_quad(p0b, p0t, p1t, p1b, n_side, n_side, n_side, n_side)


def add_curved_conduit(
    mesh: TriMesh,
    waypoints: list[Vec3],
    radius: float,
    segments: int = 10,
    corrugated: bool = False,
) -> None:
    """Sweeps a multi-segment harness conduit along waypoints with optional collar rings."""
    for i in range(len(waypoints) - 1):
        p0, p1 = waypoints[i], waypoints[i + 1]
        add_tube_between(mesh, p0, p1, radius, segments=segments, cap=True)
        if corrugated:
            mid = vec_scale(vec_add(p0, p1), 0.5)
            d = vec_sub(p1, p0)
            l = math.sqrt(vec_dot(d, d))
            if l > 0.03:
                u = vec_scale(d, 1.0 / l)
                add_tube_between(
                    mesh,
                    vec_sub(mid, vec_scale(u, 0.008)),
                    vec_add(mid, vec_scale(u, 0.008)),
                    radius * 1.24,
                    segments=segments,
                    cap=True,
                )


def add_crinkled_box(
    mesh: TriMesh,
    center: Vec3,
    rad: Vec3,
    up: Vec3,
    tan: Vec3,
    hu: float,
    hv: float,
    hw: float,
    amp: float = 0.006,
    div: int = 5,
) -> None:
    """Adds a subdivided crinkled silver-MLI foil wrapped avionics box."""
    u_n, v_n, w_n = vec_norm(rad), vec_norm(up), vec_norm(tan)

    def eval_pt(su: float, sv: float, sw: float) -> Vec3:
        cr = amp * (
            0.55 * math.sin(su * 7.3 + sv * 9.1 + sw * 5.7)
            + 0.30 * math.cos(su * 13.7 - sw * 11.3)
            + 0.15 * math.sin(sv * 17.1 + sw * 14.3)
        )
        base = vec_add(
            center,
            vec_add(vec_scale(u_n, su * hu), vec_add(vec_scale(v_n, sv * hv), vec_scale(w_n, sw * hw))),
        )
        n_off = vec_norm((su * u_n[0] + sv * v_n[0] + sw * w_n[0], su * u_n[1] + sv * v_n[1] + sw * w_n[1], su * u_n[2] + sv * v_n[2] + sw * w_n[2]))
        return vec_add(base, vec_scale(n_off, cr))

    # Build 6 subdivided faces
    faces = [
        ((1, 0, 0), u_n, v_n, w_n),
        ((-1, 0, 0), vec_scale(u_n, -1.0), v_n, w_n),
        ((0, 1, 0), v_n, u_n, w_n),
        ((0, -1, 0), vec_scale(v_n, -1.0), u_n, w_n),
        ((0, 0, 1), w_n, u_n, v_n),
        ((0, 0, -1), vec_scale(w_n, -1.0), u_n, v_n),
    ]
    for (fx, fy, fz), exp_n, _, _ in faces:
        for j in range(div):
            t0 = -1.0 + 2.0 * j / div
            t1 = -1.0 + 2.0 * (j + 1) / div
            for i in range(div):
                s0 = -1.0 + 2.0 * i / div
                s1 = -1.0 + 2.0 * (i + 1) / div
                if fx != 0:
                    p00, p10 = eval_pt(fx, s0, t0), eval_pt(fx, s1, t0)
                    p11, p01 = eval_pt(fx, s1, t1), eval_pt(fx, s0, t1)
                elif fy != 0:
                    p00, p10 = eval_pt(s0, fy, t0), eval_pt(s1, fy, t0)
                    p11, p01 = eval_pt(s1, fy, t1), eval_pt(s0, fy, t1)
                else:
                    p00, p10 = eval_pt(s0, t0, fz), eval_pt(s1, t0, fz)
                    p11, p01 = eval_pt(s1, t1, fz), eval_pt(s0, t1, fz)
                add_oriented_quad(mesh, p00, p10, p11, p01, exp_n)


def add_hollow_v_petal(
    petals: TriMesh,
    ribs: TriMesh,
    ang_deg: float,
) -> None:
    """Builds a sculpted hollow V-frame LIDS guide petal with rounded tip at y=0.000 m and rear waffle ribs."""
    ang = math.radians(ang_deg)
    ca, sa = math.cos(ang), math.sin(ang)
    rad = (ca, 0.0, sa)
    tan = (-sa, 0.0, ca)
    # Slant line: u=0 at base (r_mid=0.618, y=0.175), u=1 at tip (r_mid=0.500, y=0.000)
    r0_mid, y0_mid = 0.618, 0.175
    r1_mid, y1_mid = 0.500, 0.000
    n_out = vec_norm((0.175 * ca, -0.118, 0.175 * sa))
    n_in = vec_scale(n_out, -1.0)

    def eval_ring_pt(u: float, t: float, side_sign: float) -> Vec3:
        r_mid = r0_mid + (r1_mid - r0_mid) * u
        y = max(0.0, y0_mid + (y1_mid - y0_mid) * u)
        thick_r = 0.030 - 0.010 * max(0.0, min(1.0, u))
        r = r_mid + side_sign * 0.5 * thick_r
        return (r * ca + t * tan[0], y, r * sa + t * tan[2])

    # Closed loop of (u_out, t_out, u_in, t_in) stations around the hollow triangular window
    stations: list[tuple[float, float, float, float]] = [
        # Tip arch (5 stations reaching exact y = 0.000 at t = 0)
        (0.88, -0.056, 0.80, -0.024),
        (0.96, -0.036, 0.84, -0.013),
        (1.00, 0.000, 0.85, 0.000),
        (0.96, +0.036, 0.84, +0.013),
        (0.88, +0.056, 0.80, +0.024),
        # Right leg going to base
        (0.54, +0.122, 0.54, +0.068),
        (0.18, +0.188, 0.22, +0.118),
        (-0.14, +0.214, 0.06, +0.112),
        # Base bridge arch anchored into CaptureRing inner rim (y up to 0.236)
        (-0.35, +0.155, 0.05, +0.072),
        (-0.35, +0.055, 0.08, +0.028),
        (-0.35, -0.055, 0.08, -0.028),
        (-0.35, -0.155, 0.05, -0.072),
        # Left leg coming down from base
        (-0.14, -0.214, 0.06, -0.112),
        (0.18, -0.188, 0.22, -0.118),
        (0.54, -0.122, 0.54, -0.068),
    ]
    c_win = eval_ring_pt(0.42, 0.0, 0.0)
    m = len(stations)
    for i in range(m):
        j = (i + 1) % m
        uo0, to0, ui0, ti0 = stations[i]
        uo1, to1, ui1, ti1 = stations[j]
        oo0, oi0 = eval_ring_pt(uo0, to0, +1.0), eval_ring_pt(uo0, to0, -1.0)
        oo1, oi1 = eval_ring_pt(uo1, to1, +1.0), eval_ring_pt(uo1, to1, -1.0)
        io0, ii0 = eval_ring_pt(ui0, ti0, +1.0), eval_ring_pt(ui0, ti0, -1.0)
        io1, ii1 = eval_ring_pt(ui1, ti1, +1.0), eval_ring_pt(ui1, ti1, -1.0)
        # Outer & inner faces of frame
        add_oriented_quad(petals, oo0, oo1, io1, io0, n_out)
        add_oriented_quad(petals, oi0, ii0, ii1, oi1, n_in)
        # Outer rim bevel wall (normal pointing away from window centroid)
        m_o = vec_scale(vec_add(oo0, oo1), 0.5)
        n_rim = vec_sub(m_o, c_win)
        add_oriented_quad(petals, oo0, oi0, oi1, oo1, n_rim)
        # Inner window wall (normal pointing inward toward window centroid)
        m_i = vec_scale(vec_add(io0, io1), 0.5)
        n_win = vec_sub(c_win, m_i)
        add_oriented_quad(petals, io0, io1, ii1, ii0, n_win)

    # Bolted inner-rim base gussets tying petal legs solidly to CaptureRing (y = 0.145..0.238)
    for s_t in (-1.0, 1.0):
        g_c = eval_ring_pt(-0.18, s_t * 0.175, +0.9)
        add_oriented_box(petals, g_c, rad, (0.0, 1.0, 0.0), tan, 0.022, 0.042, 0.036)
        # Machined bolt head on outer gusset
        b_p0 = vec_add(g_c, vec_scale(rad, 0.018))
        b_p1 = vec_add(g_c, vec_scale(rad, 0.030))
        add_tube_between(ribs, b_p0, b_p1, 0.009, segments=6, cap=True)

    # Rear machined pocketed waffle stiffening ribs on back face of left & right legs
    for s_t in (-1.0, 1.0):
        # Outer & inner longitudinal leg flange ribs
        for t_b, t_t in ((0.185, 0.072), (0.125, 0.042)):
            p_b = vec_add(eval_ring_pt(0.05, s_t * t_b, +1.0), vec_scale(n_out, 0.004))
            p_t = vec_add(eval_ring_pt(0.76, s_t * t_t, +1.0), vec_scale(n_out, 0.004))
            add_tube_between(ribs, p_b, p_t, 0.0055, segments=6, cap=True)
        # 4 transverse waffle cross-ribs creating recessed pockets along each leg
        for u_cross in (0.14, 0.32, 0.50, 0.68):
            frac = (u_cross - 0.05) / 0.71
            t_out_c = s_t * (0.185 + (0.072 - 0.185) * frac)
            t_in_c = s_t * (0.125 + (0.042 - 0.125) * frac)
            pc0 = vec_add(eval_ring_pt(u_cross, t_out_c, +1.0), vec_scale(n_out, 0.004))
            pc1 = vec_add(eval_ring_pt(u_cross, t_in_c, +1.0), vec_scale(n_out, 0.004))
            add_tube_between(ribs, pc0, pc1, 0.005, segments=6, cap=True)


def add_siemens_star_target(
    black_mesh: TriMesh,
    white_mesh: TriMesh,
    center_y: float,
    radius: float,
    thickness: float,
) -> None:
    """Adds an 8-sector alternating black/white Siemens-star docking target centered at [0, y, 0]."""
    y0 = center_y - 0.5 * thickness
    y1 = center_y + 0.5 * thickness
    sub_segs = 4  # 4 radial facets per 45 deg sector -> 32-gon smooth circle
    for sector in range(8):
        target = black_mesh if (sector % 2 == 0) else white_mesh
        a_start = sector * (math.pi / 4.0)
        a_end = (sector + 1) * (math.pi / 4.0)
        c_bot = (0.0, y0, 0.0)
        c_top = (0.0, y1, 0.0)
        for s in range(sub_segs):
            a0 = a_start + (a_end - a_start) * (s / sub_segs)
            a1 = a_start + (a_end - a_start) * ((s + 1) / sub_segs)
            p0b = (radius * math.cos(a0), y0, radius * math.sin(a0))
            p1b = (radius * math.cos(a1), y0, radius * math.sin(a1))
            p0t = (radius * math.cos(a0), y1, radius * math.sin(a0))
            p1t = (radius * math.cos(a1), y1, radius * math.sin(a1))
            add_oriented_tri(target, c_bot, p0b, p1b, (0.0, -1.0, 0.0))
            add_oriented_tri(target, c_top, p1t, p0t, (0.0, 1.0, 0.0))
            am = 0.5 * (a0 + a1)
            add_oriented_quad(target, p0b, p0t, p1t, p1b, (math.cos(am), 0.0, math.sin(am)))
        # Radial dividing walls at sector boundaries so each wedge is watertight
        for ab, side_s in ((a_start, -1.0), (a_end, 1.0)):
            ca, sa = math.cos(ab), math.sin(ab)
            n_wall = (side_s * sa, 0.0, -side_s * ca)
            pb = (radius * ca, y0, radius * sa)
            pt = (radius * ca, y1, radius * sa)
            add_oriented_quad(target, c_bot, c_top, pt, pb, n_wall)


def build_scm(meshes: dict[str, tuple[str, TriMesh]]) -> None:
    """Builds high-fidelity NASA STS-125 Soft Capture Mechanism (/HST/SCM)."""
    r_pitch = 0.686

    # 1. CaptureRing (MatScmWhiteThermal): 54" open LIDS passive docking ring (y = 0.14..0.24 m)
    cap_ring = TriMesh()
    add_y_revolved_profile(
        cap_ring,
        [
            (0.605, 0.148),
            (0.613, 0.140),
            (0.767, 0.140),
            (0.775, 0.148),
            (0.775, 0.215),
            (0.762, 0.220),
            (0.762, 0.240),
            (0.605, 0.240),
        ],
        segments=64,
    )
    # 3 white outer radial alignment index tab housings at 0, 120, 240 deg
    for ang_deg in (0.0, 120.0, 240.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        add_oriented_box(cap_ring, (0.785 * ca, 0.195, 0.785 * sa), rad, (0.0, 1.0, 0.0), tan, 0.026, 0.055, 0.032)
    meshes["SCM/CaptureRing"] = ("MatScmWhiteThermal", cap_ring)

    # 2. StrikerPlates (MatScmMachinedAl): 3 circular 200-lbf striker pads at 30, 150, 270 deg
    strikers = TriMesh()
    for ang_deg in (30.0, 150.0, 270.0):
        ang = math.radians(ang_deg)
        c_pad = (r_pitch * math.cos(ang), 0.138, r_pitch * math.sin(ang))
        add_disk_y(strikers, c_pad, 0.055, 0.136, 0.142, segments=24)
        add_disk_y(strikers, c_pad, 0.044, 0.134, 0.1365, segments=24)
    meshes["SCM/StrikerPlates"] = ("MatScmMachinedAl", strikers)

    # 3. RingFastenerBores (MatDarkAnodized): 3 pairs of dual bore collars + outer index inserts
    bores = TriMesh()
    for ang_deg in (350.0, 110.0, 230.0):
        for d_r in (-0.020, 0.020):
            ang = math.radians(ang_deg)
            rr = r_pitch + d_r
            add_disk_y(bores, (rr * math.cos(ang), 0.139, rr * math.sin(ang)), 0.011, 0.138, 0.142, segments=12)
    for ang_deg in (0.0, 120.0, 240.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        add_oriented_box(bores, (0.808 * ca, 0.195, 0.808 * sa), rad, (0.0, 1.0, 0.0), tan, 0.010, 0.038, 0.020)
    meshes["SCM/RingFastenerBores"] = ("MatDarkAnodized", bores)

    # 4. GuidePetals (MatScmWhiteThermal) & GuidePetalRibs (MatScmMachinedAl): 60, 180, 300 deg
    petals = TriMesh()
    petal_ribs = TriMesh()
    for ang_deg in (60.0, 180.0, 300.0):
        add_hollow_v_petal(petals, petal_ribs, ang_deg)
    meshes["SCM/GuidePetals"] = ("MatScmWhiteThermal", petals)
    meshes["SCM/GuidePetalRibs"] = ("MatScmMachinedAl", petal_ribs)

    # 5. OuterRing (MatScmWhiteThermal): open internal triangular / Y-truss sub-frame (y = 0.24..0.55 m)
    outer = TriMesh()
    # Thin aft structural ring behind CaptureRing (open center, r = 0.63..0.765)
    add_y_annulus(outer, 0.240, 0.278, 0.625, 0.765, segments=48)
    # 3 open chordal bulkhead adapter beams at ~72" (R = 0.915 m) forming triangular sub-frame
    for k in range(3):
        a0 = math.radians(90.0 + k * 120.0)
        a1 = math.radians(90.0 + (k + 1) * 120.0)
        p0 = (0.915 * math.cos(a0), 0.525, 0.915 * math.sin(a0))
        p1 = (0.915 * math.cos(a1), 0.525, 0.915 * math.sin(a1))
        beam_dir = vec_norm(vec_sub(p1, p0))
        beam_out = vec_norm(vec_cross((0.0, 1.0, 0.0), beam_dir))
        if vec_dot(beam_out, vec_add(p0, p1)) < 0.0:
            beam_out = vec_scale(beam_out, -1.0)
        beam_mid = vec_scale(vec_add(p0, p1), 0.5)
        beam_len = math.sqrt(vec_dot(vec_sub(p1, p0), vec_sub(p1, p0)))
        # Top & bottom flanged C-channel chords with lightening gaps
        for y_c in (0.485, 0.555):
            add_oriented_box(outer, (beam_mid[0], y_c, beam_mid[2]), beam_dir, (0.0, 1.0, 0.0), beam_out, 0.44 * beam_len, 0.016, 0.036)
        # Web posts dividing chordal beam into open truss bays
        for frac in (-0.32, -0.10, 0.10, 0.32):
            wp = vec_add(beam_mid, vec_scale(beam_dir, frac * beam_len))
            add_oriented_box(outer, (wp[0], 0.520, wp[2]), beam_dir, (0.0, 1.0, 0.0), beam_out, 0.022, 0.032, 0.032)

    # 3 Y-truss riser arms at 90, 210, 330 deg connecting CaptureRing to 72" footprint + clamps
    for ang_deg in (90.0, 210.0, 330.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        # Twin side flanged box-beam chords with recessed lightening cutouts (r = 0.67..1.14, y = 0.25..0.56)
        for s_t in (-0.075, 0.075):
            c_bot = vec_add((0.90 * ca, 0.275, 0.90 * sa), vec_scale(tan, s_t))
            c_top = vec_add((0.92 * ca, 0.545, 0.92 * sa), vec_scale(tan, s_t))
            add_oriented_box(outer, c_bot, rad, (0.0, 1.0, 0.0), tan, 0.22, 0.018, 0.020)
            add_oriented_box(outer, c_top, rad, (0.0, 1.0, 0.0), tan, 0.24, 0.020, 0.022)
            for rr in (0.71, 0.88, 1.08):
                add_oriented_box(outer, vec_add((rr * ca, 0.41, rr * sa), vec_scale(tan, s_t)), rad, (0.0, 1.0, 0.0), tan, 0.024, 0.135, 0.020)
        # Inner aft cross-rib bridging left/right chords at r=0.72 and r=1.10
        add_oriented_box(outer, (0.71 * ca, 0.28, 0.71 * sa), rad, (0.0, 1.0, 0.0), tan, 0.040, 0.025, 0.095)
        add_oriented_box(outer, (1.10 * ca, 0.52, 1.10 * sa), rad, (0.0, 1.0, 0.0), tan, 0.045, 0.045, 0.095)
        # Diagonal Y-truss struts from CaptureRing back face (±26 deg) to outer riser node
        for d_ang in (-26.0, 26.0):
            a_s = math.radians(ang_deg + d_ang)
            p_ring = (0.70 * math.cos(a_s), 0.265, 0.70 * math.sin(a_s))
            p_node = vec_add((0.92 * ca, 0.520, 0.92 * sa), vec_scale(tan, 0.065 if d_ang > 0 else -0.065))
            add_tube_between(outer, p_ring, p_node, 0.022, segments=10, cap=True)
    meshes["SCM/OuterRing"] = ("MatScmWhiteThermal", outer)

    # 6. BerthingClamps (MatScmWhiteThermal) & BerthingClampHardware (MatScmMachinedAl)
    clamps = TriMesh()
    clamp_hw = TriMesh()
    for ang_deg in (90.0, 210.0, 330.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        up = (0.0, 1.0, 0.0)
        # Sculpted white clamp housing & riser saddle (r = 1.13..1.31, y = 0.42..0.59)
        add_oriented_box(clamps, (1.20 * ca, 0.495, 1.20 * sa), rad, up, tan, 0.085, 0.072, 0.082)
        for s_t in (-0.065, 0.065):
            # Bear-claw jaw cheeks reaching toward aft bulkhead pin
            add_oriented_box(clamps, vec_add((1.28 * ca, 0.555, 1.28 * sa), vec_scale(tan, s_t)), rad, up, tan, 0.068, 0.048, 0.020)
            # Machined metal jaw fingers & clevis saddle gripping pin
            add_oriented_box(clamp_hw, vec_add((1.31 * ca, 0.575, 1.31 * sa), vec_scale(tan, s_t * 0.78)), rad, up, tan, 0.042, 0.032, 0.014)
        # Captured cylindrical FSS berthing pin (r = 1.30, y = 0.565)
        p_pin0 = vec_add((1.30 * ca, 0.565, 1.30 * sa), vec_scale(tan, -0.105))
        p_pin1 = vec_add((1.30 * ca, 0.565, 1.30 * sa), vec_scale(tan, +0.105))
        add_tube_between(clamp_hw, p_pin0, p_pin1, 0.021, segments=12, cap=True)
        # Bulkhead foot pads (y = 0.575..0.605) + hex EVA drive bolt boss
        add_oriented_box(clamp_hw, (1.26 * ca, 0.590, 1.26 * sa), rad, up, tan, 0.055, 0.016, 0.088)
        b_p0 = (1.16 * ca, 0.420, 1.16 * sa)
        b_p1 = (1.21 * ca, 0.375, 1.21 * sa)
        add_tube_between(clamp_hw, b_p0, b_p1, 0.022, segments=6, cap=True)
        # Actuator linkage rod
        add_tube_between(clamp_hw, (1.12 * ca, 0.47, 1.12 * sa), (1.28 * ca, 0.54, 1.28 * sa), 0.014, segments=8, cap=True)
    meshes["SCM/BerthingClamps"] = ("MatScmWhiteThermal", clamps)
    meshes["SCM/BerthingClampHardware"] = ("MatScmMachinedAl", clamp_hw)

    # 7. HarnessRouting (MatScmWhiteThermal) & SilverMliBox (MatSilverMliFoil)
    mli_box = TriMesh()
    ang_box = math.radians(317.0)
    cb, sb = math.cos(ang_box), math.sin(ang_box)
    add_crinkled_box(
        mli_box,
        (1.04 * cb, 0.465, 1.04 * sb),
        (cb, 0.0, sb),
        (0.0, 1.0, 0.0),
        (-sb, 0.0, cb),
        hu=0.085,
        hv=0.095,
        hw=0.115,
        amp=0.007,
        div=6,
    )
    meshes["SCM/SilverMliBox"] = ("MatSilverMliFoil", mli_box)

    harness = TriMesh()
    # Dual corrugated harness conduits from 317 deg silver MLI box to CaptureRing & 330 deg clamp
    add_curved_conduit(
        harness,
        [
            (0.98 * cb, 0.42, 0.98 * sb),
            (0.86 * math.cos(math.radians(312.0)), 0.36, 0.86 * math.sin(math.radians(312.0))),
            (0.75 * math.cos(math.radians(305.0)), 0.27, 0.75 * math.sin(math.radians(305.0))),
        ],
        radius=0.015,
        segments=8,
        corrugated=True,
    )
    add_curved_conduit(
        harness,
        [
            (1.02 * cb, 0.48, 1.02 * sb),
            (0.90 * math.cos(math.radians(322.0)), 0.42, 0.90 * math.sin(math.radians(322.0))),
            (0.76 * math.cos(math.radians(326.0)), 0.27, 0.76 * math.sin(math.radians(326.0))),
        ],
        radius=0.013,
        segments=8,
        corrugated=True,
    )
    # Conduits along 90 deg and 210 deg riser arms
    for ang_deg in (90.0, 210.0):
        a0 = math.radians(ang_deg + 4.0)
        a1 = math.radians(ang_deg + 10.0)
        add_curved_conduit(
            harness,
            [
                (1.16 * math.cos(a0), 0.54, 1.16 * math.sin(a0)),
                (0.95 * math.cos(a1), 0.46, 0.95 * math.sin(a1)),
                (0.75 * math.cos(a1), 0.27, 0.75 * math.sin(a1)),
            ],
            radius=0.014,
            segments=8,
            corrugated=True,
        )
    meshes["SCM/HarnessRouting"] = ("MatScmWhiteThermal", harness)

    # 8. OpticalTargetBridge (MatScmWhiteThermal), OpticalTarget (MatOptTargetBlack), OpticalTargetWhite (MatOptTargetWhite)
    opt_bridge = TriMesh()
    # Open white Y-bridge inside CaptureRing (y = 0.30..0.39 m) leaving open sightlines
    for ang_deg in (90.0, 210.0, 330.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        p_arm_in = (0.04 * ca, 0.345, 0.04 * sa)
        p_arm_out = (0.615 * ca, 0.275, 0.615 * sa)
        add_tube_between(opt_bridge, p_arm_in, p_arm_out, 0.022, segments=8, cap=True)
    add_box(opt_bridge, -0.095, 0.095, 0.320, 0.385, -0.095, 0.095)
    meshes["SCM/OpticalTargetBridge"] = ("MatScmWhiteThermal", opt_bridge)

    opt_black = TriMesh()
    opt_white = TriMesh()
    # Triangular optical alignment baffle mounted on cross-bridge (y = 0.26..0.38 m)
    # Left & right angled black baffle wings meeting at central spine
    for sx in (-1.0, 1.0):
        # Angled wedge wing spanning |x| = 0.02..0.24, z = -0.11..0.11, y = 0.265..0.375
        add_oriented_box(
            opt_black,
            (sx * 0.115, 0.320, -0.015),
            vec_norm((sx * 0.92, 0.0, 0.39)),
            (0.0, 1.0, 0.0),
            vec_norm((-sx * 0.39, 0.0, 0.92)),
            0.125,
            0.036,
            0.022,
        )
        # White outer wing trim & angled calibration hash tick marks on -Y face
        add_oriented_box(
            opt_white,
            (sx * 0.125, 0.320, -0.040),
            vec_norm((sx * 0.92, 0.0, 0.39)),
            (0.0, 1.0, 0.0),
            vec_norm((-sx * 0.39, 0.0, 0.92)),
            0.130,
            0.026,
            0.008,
        )
        for ti in range(6):
            frac = -0.65 + 1.30 * (ti / 5.0)
            tx = sx * (0.115 + frac * 0.095 * 0.92)
            tz = -0.015 + frac * 0.095 * 0.39
            add_oriented_box(
                opt_white,
                (tx, 0.281, tz),
                vec_norm((sx * 0.92, 0.0, 0.39)),
                (0.0, 1.0, 0.0),
                vec_norm((-sx * 0.39, 0.0, 0.92)),
                0.007,
                0.004,
                0.024,
            )
    # Central black baffle body + slender axial standoff post (r = 0.012, y = 0.183..0.340)
    add_box(opt_black, -0.085, 0.085, 0.285, 0.355, -0.045, 0.125)
    add_tube_between(opt_black, (0.0, 0.183, 0.0), (0.0, 0.340, 0.0), 0.012, segments=14, cap=True)
    # Circular 8-sector alternating black/white Siemens-star docking target (D = 0.19 m at y = 0.180 m)
    add_siemens_star_target(opt_black, opt_white, center_y=0.180, radius=0.095, thickness=0.006)
    meshes["SCM/OpticalTarget"] = ("MatOptTargetBlack", opt_black)
    meshes["SCM/OpticalTargetWhite"] = ("MatOptTargetWhite", opt_white)

    # 9. RnsRetroreflectors (MatDarkAnodized) & RnsPrisms (MatOpticalGlass): 0, 120, 240 deg
    retro_housings = TriMesh()
    retro_prisms = TriMesh()
    for ang_deg in (0.0, 120.0, 240.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        tan = (-sa, 0.0, ca)
        aim_y = vec_norm((-0.24 * ca, -0.970, -0.24 * sa))
        aim_r = vec_norm(vec_cross(aim_y, tan))
        base_c = (0.855 * ca, 0.175, 0.855 * sa)
        add_oriented_box(retro_housings, base_c, aim_r, aim_y, tan, 0.044, 0.036, 0.070)
        # Bracket tying housing to CaptureRing outer wall
        add_oriented_box(retro_housings, (0.805 * ca, 0.215, 0.805 * sa), (ca, 0.0, sa), (0.0, 1.0, 0.0), tan, 0.038, 0.024, 0.055)
        for t_off in (-0.040, 0.0, 0.040):
            pc = vec_add(vec_add(base_c, vec_scale(aim_y, 0.035)), vec_scale(tan, t_off))
            add_tube_between(
                retro_prisms,
                vec_add(pc, vec_scale(aim_y, -0.004)),
                vec_add(pc, vec_scale(aim_y, 0.015)),
                0.015,
                segments=6,
                cap=True,
            )
    meshes["SCM/RnsRetroreflectors"] = ("MatDarkAnodized", retro_housings)
    meshes["SCM/RnsPrisms"] = ("MatOpticalGlass", retro_prisms)

    # 10. AftBulkheadDetails: mounted flush on HST -V1 aft bulkhead (y = 0.580..0.608 m, R < 2.10 m)
    bh_metal = TriMesh()
    bh_dark = TriMesh()
    bh_kapton = TriMesh()
    bh_conduit = TriMesh()

    # 2 circular screened aft vent ports (r = 0.32 m) at 250 deg and 298 deg (r_center = 1.58 m -> max R = 1.90 m)
    for ang_deg in (250.0, 298.0):
        ang = math.radians(ang_deg)
        vx, vz = 1.58 * math.cos(ang), 1.58 * math.sin(ang)
        # Outer metallic rim ring (r_in=0.295, r_out=0.320, y=0.580..0.605)
        segs = 32
        for i in range(segs):
            a0 = 2.0 * math.pi * i / segs
            a1 = 2.0 * math.pi * (i + 1) / segs
            c0, s0, c1, s1 = math.cos(a0), math.sin(a0), math.cos(a1), math.sin(a1)
            ri, ro = 0.295, 0.320
            yb, yt = 0.580, 0.605
            p_ob0, p_ob1 = (vx + ro * c0, yb, vz + ro * s0), (vx + ro * c1, yb, vz + ro * s1)
            p_ot0, p_ot1 = (vx + ro * c0, yt, vz + ro * s0), (vx + ro * c1, yt, vz + ro * s1)
            p_ib0, p_ib1 = (vx + ri * c0, yb, vz + ri * s0), (vx + ri * c1, yb, vz + ri * s1)
            p_it0, p_it1 = (vx + ri * c0, yt, vz + ri * s0), (vx + ri * c1, yt, vz + ri * s1)
            cm, sm = math.cos(0.5 * (a0 + a1)), math.sin(0.5 * (a0 + a1))
            add_oriented_quad(bh_metal, p_ob0, p_ib0, p_ib1, p_ob1, (0.0, -1.0, 0.0))
            add_oriented_quad(bh_metal, p_ob0, p_ot0, p_ot1, p_ob1, (cm, 0.0, sm))
            add_oriented_quad(bh_metal, p_ib0, p_ib1, p_it1, p_it0, (-cm, 0.0, -sm))
        # Dark recessed interior plate (y = 0.5825..0.5845, cleanly in front of 0.585 stiffening ring)
        add_disk_y(bh_dark, (vx, 0.583, vz), 0.296, 0.5825, 0.5845, segments=28)
        # Cross-hatched metallic vent screen bars (y = 0.5805..0.5825)
        for off in (-0.21, -0.14, -0.07, 0.0, 0.07, 0.14, 0.21):
            span = math.sqrt(max(0.01, 0.290 * 0.290 - off * off))
            add_box(bh_metal, vx - span, vx + span, 0.5805, 0.5825, vz + off - 0.004, vz + off + 0.004)
            add_box(bh_metal, vx + off - 0.004, vx + off + 0.004, 0.5805, 0.5825, vz - span, vz + span)

    # Amber/gold Kapton seam strips across aft bulkhead (y = 0.594..0.602 m, R < 2.04 m)
    for p0_xz, p1_xz, hw in (
        ((-1.60, 0.85), (-0.42, -1.65), 0.048),
        ((0.40, 1.72), (1.65, -0.82), 0.045),
        ((-1.25, -1.25), (1.35, -1.15), 0.042),
    ):
        dx, dz = p1_xz[0] - p0_xz[0], p1_xz[1] - p0_xz[1]
        l = math.hypot(dx, dz)
        u_d = (dx / l, 0.0, dz / l)
        w_d = (-dz / l, 0.0, dx / l)
        c_s = (0.5 * (p0_xz[0] + p1_xz[0]), 0.598, 0.5 * (p0_xz[1] + p1_xz[1]))
        add_oriented_box(bh_kapton, c_s, u_d, (0.0, 1.0, 0.0), w_d, 0.5 * l, 0.004, hw)

    # Tangential external umbilical conduit rail + twin base connectors (-X/-Z quadrant)
    u_p0 = (-1.62, 0.588, 0.82)
    u_p1 = (-0.48, 0.588, -1.62)
    u_dir = vec_norm(vec_sub(u_p1, u_p0))
    u_perp = (-u_dir[2], 0.0, u_dir[0])
    u_len = math.sqrt(vec_dot(vec_sub(u_p1, u_p0), vec_sub(u_p1, u_p0)))
    u_mid = vec_scale(vec_add(u_p0, u_p1), 0.5)
    add_oriented_box(bh_conduit, u_mid, u_dir, (0.0, 1.0, 0.0), u_perp, 0.5 * u_len, 0.008, 0.032)
    for s_off in (-0.018, 0.018):
        p_c0 = vec_add(u_p0, vec_scale(u_perp, s_off))
        p_c1 = vec_add(u_p1, vec_scale(u_perp, s_off))
        add_tube_between(bh_metal, (p_c0[0], 0.589, p_c0[2]), (p_c1[0], 0.589, p_c1[2]), 0.008, segments=8, cap=True)
    # Twin cylindrical umbilical base connectors near u_p1
    for s_c in (-0.055, 0.055):
        c_pos = vec_add((-0.58, 0.592, -1.45), vec_scale(u_perp, s_c))
        add_disk_y(bh_metal, c_pos, 0.028, 0.582, 0.606, segments=14)
        add_disk_y(bh_conduit, c_pos, 0.018, 0.580, 0.583, segments=12)

    # EVA U-bracket handrail above 330 deg silver MLI box (r ~ 1.66 m, y = 0.580..0.606 m)
    hr_c = (1.36, 0.594, -0.94)
    hr_u = vec_norm((0.94, 0.0, 1.36))
    hr_v = vec_norm((-1.36, 0.0, 0.94))
    for s_h in (-0.11, 0.11):
        leg_c = vec_add(hr_c, vec_scale(hr_u, s_h))
        add_oriented_box(bh_conduit, leg_c, hr_u, (0.0, 1.0, 0.0), hr_v, 0.012, 0.013, 0.032)
    g0 = vec_add((1.36, 0.589, -0.94), vec_scale(hr_u, -0.12))
    g1 = vec_add((1.36, 0.589, -0.94), vec_scale(hr_u, +0.12))
    add_tube_between(bh_metal, g0, g1, 0.0085, segments=8, cap=True)

    meshes["SCM/AftBulkheadDetails"] = ("MatScmMachinedAl", bh_metal)
    meshes["SCM/AftBulkheadVents"] = ("MatDarkAnodized", bh_dark)
    meshes["SCM/AftBulkheadKapton"] = ("MatGoldKapton", bh_kapton)
    meshes["SCM/AftBulkheadConduit"] = ("MatDarkAnodized", bh_conduit)


def build_aft_shroud(meshes: dict[str, tuple[str, TriMesh]]) -> None:
    """Builds photo-faithful post-SM4 Aft Shroud (/HST/AftShroud, y = 0.60..4.80 m)."""
    # 1. Quilted NOBL Silver Foil Hull (48 x 24 grid, 12 x 6 blanket bays) + Aft/Fore Bulkhead caps
    hull = TriMesh()
    add_quilted_cylinder(
        hull,
        0.60,
        4.80,
        2.135,
        2.135,
        segs_u=48,
        segs_v=24,
        offset_fn=lambda t, y: nobl_offset(t, y, 0.60, 4.80, n_u=12, n_v=6, amp=0.0085),
        cap_bottom=True,
        cap_top=True,
    )
    # Radial stiffening rings on aft bulkhead (y = 0.595..0.60)
    add_y_annulus(hull, 0.585, 0.602, 1.32, 1.38, segments=36)
    add_y_annulus(hull, 0.585, 0.602, 1.85, 1.92, segments=36)
    meshes["AftShroud/Hull"] = ("MatNoblSilverFoil", hull)

    # 2. Raised curved Axial SI Instrument Bay Doors (45, 135, 225, 315 deg) + machined latches
    axial_bays = TriMesh()
    bay_hw = TriMesh()
    kapton = TriMesh()
    for ang_deg in (45.0, 135.0, 225.0, 315.0):
        add_curved_sector_door(axial_bays, ang_deg, 14.0, 0.90, 4.42, 2.132, 2.205, segs_u=8, segs_v=12, quilt_amp=0.006)
        # Corner hinge knuckles & center latch bar
        for dy in (1.15, 2.66, 4.18):
            a_h = math.radians(ang_deg - 13.5)
            ch, sh = math.cos(a_h), math.sin(a_h)
            add_oriented_box(kapton, (2.18 * ch, dy, 2.18 * sh), (ch, 0.0, sh), (0.0, 1.0, 0.0), (-sh, 0.0, ch), 0.032, 0.11, 0.035)
        for dy in (1.55, 3.75):
            a_l = math.radians(ang_deg + 13.5)
            cl, sl = math.cos(a_l), math.sin(a_l)
            add_oriented_box(bay_hw, (2.18 * cl, dy, 2.18 * sl), (cl, 0.0, sl), (0.0, 1.0, 0.0), (-sl, 0.0, cl), 0.030, 0.075, 0.032)
    meshes["AftShroud/AxialBays"] = ("MatNoblSilverFoil", axial_bays)
    meshes["AftShroud/BayHardware"] = ("MatTitaniumMachined", bay_hw)

    # 3. ASCS Radiator Panel (+X quadrant at 0 deg, y = 1.35..3.55 m, matte thermal white)
    ascs = TriMesh()
    add_curved_sector_door(ascs, 0.0, 14.5, 1.35, 3.55, 2.132, 2.182, segs_u=8, segs_v=10, quilt_amp=0.0)
    # Axial heat-pipe cooling ribs on radiator face
    for d_ang in (-9.0, -3.0, 3.0, 9.0):
        ar = math.radians(d_ang)
        cr, sr = math.cos(ar), math.sin(ar)
        add_tube_between(ascs, (2.192 * cr, 1.42, 2.192 * sr), (2.192 * cr, 3.48, 2.192 * sr), 0.014, segments=8)
    meshes["AftShroud/AscsRadiator"] = ("MatRadiatorWhite", ascs)

    # 4. 3 Baffled Fixed Head Star Tracker (FHST) conical hoods near aft skirt (90, 180, 270 deg)
    fhst_housings = TriMesh()
    fhst_baffles = TriMesh()
    for ang_deg in (90.0, 180.0, 270.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        # Mounting box & cylindrical barrel on aft skirt (y = 1.05..1.45 m)
        p_base = (2.13 * ca, 1.22, 2.13 * sa)
        add_oriented_box(fhst_housings, (2.16 * ca, 1.22, 2.16 * sa), rad, (0.0, 1.0, 0.0), tan, 0.08, 0.16, 0.12)
        # Conical optical baffle hood pointing radially outward + slightly forward
        aim = vec_norm((0.88 * ca, 0.47, 0.88 * sa))
        p_neck = vec_add(p_base, vec_scale(aim, 0.12))
        p_hood = vec_add(p_base, vec_scale(aim, 0.34))
        add_tube_between(fhst_housings, p_base, p_neck, 0.095, segments=14)
        # Flared hollow dark-anodized conical hood
        u_b = tan
        v_b = vec_norm(vec_cross(aim, u_b))
        segs = 16
        pts: list[list[Vec3]] = [[], [], [], []]
        nrms: list[list[Vec3]] = [[], [], [], []]
        uvs: list[list[Vec2]] = [[], [], [], []]
        for i in range(segs + 1):
            a = 2.0 * math.pi * (i % segs) / segs
            ca_b, sa_b = math.cos(a), math.sin(a)
            rn = vec_add(vec_scale(u_b, ca_b), vec_scale(v_b, sa_b))
            r0_o, r1_o = 0.095, 0.135
            r0_i, r1_i = 0.080, 0.118
            pts[0].append(vec_add(p_neck, vec_scale(rn, r0_o)))
            pts[1].append(vec_add(p_hood, vec_scale(rn, r1_o)))
            pts[2].append(vec_add(p_hood, vec_scale(rn, r1_i)))
            pts[3].append(vec_add(p_neck, vec_scale(rn, r0_i)))
            nrms[0].append(rn)
            nrms[1].append(rn)
            nrms[2].append(vec_scale(rn, -1.0))
            nrms[3].append(vec_scale(rn, -1.0))
            for row in uvs:
                row.append((i / segs, 0.0))
        add_surface_grid(fhst_baffles, pts, nrms, uvs, flip_winding=True)
    meshes["AftShroud/FhstHousings"] = ("MatTitaniumMachined", fhst_housings)
    meshes["AftShroud/FhstBaffles"] = ("MatDarkAnodized", fhst_baffles)

    # 5. 2 Flight Releasable Grapple Fixtures (FRGF) at 180 deg (y=2.45) and 90 deg (y=3.20)
    gr_plates = TriMesh()
    gr_pins = TriMesh()
    for ang_deg, gy in ((180.0, 2.45), (90.0, 3.20)):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        p0 = (2.13 * ca, gy, 2.13 * sa)
        p1 = (2.17 * ca, gy, 2.17 * sa)
        add_tube_between(gr_plates, p0, p1, 0.19, segments=18)
        # Gold RMS grapple shaft + tip knob
        add_tube_between(gr_pins, p1, (2.39 * ca, gy, 2.39 * sa), 0.022, segments=10)
        add_tube_between(gr_pins, (2.36 * ca, gy, 2.36 * sa), (2.41 * ca, gy, 2.41 * sa), 0.036, segments=10)
        # Alignment target fin
        add_oriented_box(gr_plates, (2.185 * ca, gy + 0.09, 2.185 * sa), rad, (0.0, 1.0, 0.0), tan, 0.020, 0.055, 0.010)
    meshes["AftShroud/GrFixtures"] = ("MatTitaniumMachined", gr_plates)
    meshes["AftShroud/GrFixturePins"] = ("MatHandrailGold", gr_pins)

    # 6. Gold EVA Handrails along axial bays & aft skirt
    handrails = TriMesh()
    for ang_deg in (45.0, 135.0, 225.0, 315.0):
        ang = math.radians(ang_deg + 16.5)
        ca, sa = math.cos(ang), math.sin(ang)
        for y0, y1 in ((1.35, 1.95), (3.15, 3.75)):
            add_tube_between(handrails, (2.13 * ca, y0, 2.13 * sa), (2.21 * ca, y0, 2.21 * sa), 0.014, segments=8)
            add_tube_between(handrails, (2.13 * ca, y1, 2.13 * sa), (2.21 * ca, y1, 2.21 * sa), 0.014, segments=8)
            add_tube_between(handrails, (2.21 * ca, y0 - 0.02, 2.21 * sa), (2.21 * ca, y1 + 0.02, 2.21 * sa), 0.016, segments=8)
    meshes["AftShroud/EvaHandrails"] = ("MatHandrailGold", handrails)

    # 7. Aft Shroud Gold Kapton Trim (crinkled fore/aft collars + axial cable harness channels)
    add_quilted_cylinder(
        kapton, 0.60, 0.80, 2.146, 2.146, segs_u=48, segs_v=6, offset_fn=lambda t, y: kapton_offset(t, y, 0.0045)
    )
    add_quilted_cylinder(
        kapton, 4.62, 4.80, 2.146, 2.146, segs_u=48, segs_v=6, offset_fn=lambda t, y: kapton_offset(t, y, 0.0045)
    )
    # 2 axial cable harness bundles
    for ang_deg in (198.0, 342.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        add_tube_between(kapton, (2.155 * ca, 0.78, 2.155 * sa), (2.155 * ca, 4.64, 2.155 * sa), 0.032, segments=10)
    meshes["AftShroud/KaptonTrim"] = ("MatGoldKapton", kapton)


def build_ssm(meshes: dict[str, tuple[str, TriMesh]]) -> None:
    """Builds 10-bay decagonal Support Systems Module (/HST/SSM, y = 4.80..6.90 m)."""
    ssm_bus = TriMesh()
    phase = math.pi / 10.0
    add_y_frustum(ssm_bus, 4.80, 2.135, 6.90, 2.135, segments=10, cap_bottom=True, cap_top=True, phase=phase, flat_sides=True)
    # SADM mounting bosses at ±X (y=6.20) & HGA base pedestals at ±Z (y=6.10)
    for sx in (-1.0, 1.0):
        add_tube_between(ssm_bus, (sx * 2.00, 6.20, 0.0), (sx * 2.24, 6.20, 0.0), 0.16, segments=16)
    for sz in (-1.0, 1.0):
        add_tube_between(ssm_bus, (0.0, 6.10, sz * 1.98), (0.0, 6.10, sz * 2.14), 0.14, segments=16)
    meshes["SSM/EquipmentSection"] = ("MatNoblSilverFoil", ssm_bus)

    bay_foil = TriMesh()
    bay_rad = TriMesh()
    bay_kapton = TriMesh()
    bay_louvers = TriMesh()
    bay_rails = TriMesh()
    r_face = 2.135 * math.cos(math.pi / 10.0)  # ~2.0305 m flat face radius

    for bay in range(10):
        ang = math.radians(bay * 36.0)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        up = (0.0, 1.0, 0.0)
        c_bay = (r_face * ca, 5.85, r_face * sa)

        if bay in (1, 3, 6, 8):
            # Quilted NOBL silver foil bay door + handrail
            add_oriented_box(bay_foil, vec_add(c_bay, vec_scale(rad, 0.025)), rad, up, tan, 0.032, 0.78, 0.52)
            # Handrail on bay frame
            hr_p0 = vec_add(vec_add(c_bay, vec_scale(rad, 0.075)), (0.0, -0.35, 0.0))
            hr_p1 = vec_add(vec_add(c_bay, vec_scale(rad, 0.075)), (0.0, +0.35, 0.0))
            add_tube_between(bay_rails, hr_p0, hr_p1, 0.015, segments=8)
        elif bay in (4, 9):
            # Matte-white thermal radiator bay + dark anodized louver slats
            add_oriented_box(bay_rad, vec_add(c_bay, vec_scale(rad, 0.025)), rad, up, tan, 0.028, 0.78, 0.52)
            for row_y in (-0.48, -0.24, 0.0, 0.24, 0.48):
                lc = vec_add(vec_add(c_bay, vec_scale(rad, 0.055)), (0.0, row_y, 0.0))
                add_oriented_box(bay_louvers, lc, rad, up, tan, 0.012, 0.025, 0.44)
        else:
            # Gold Kapton avionics/sensor bay cover (bays 0, 2, 5, 7) + dark louver vent
            add_oriented_box(bay_kapton, vec_add(c_bay, vec_scale(rad, 0.025)), rad, up, tan, 0.030, 0.78, 0.52)
            # Sensor box & vent below SADM/HGA ports
            vc = vec_add(vec_add(c_bay, vec_scale(rad, 0.058)), (0.0, -0.45, 0.0))
            add_oriented_box(bay_louvers, vc, rad, up, tan, 0.025, 0.16, 0.22)

    # Circumferential gold Kapton separation collars at y = 4.80 & y = 6.90
    add_quilted_cylinder(
        bay_kapton, 4.80, 4.94, 2.148, 2.148, segs_u=40, segs_v=5, offset_fn=lambda t, y: kapton_offset(t, y, 0.004)
    )
    add_quilted_cylinder(
        bay_kapton, 6.76, 6.90, 2.148, 2.148, segs_u=40, segs_v=5, offset_fn=lambda t, y: kapton_offset(t, y, 0.004)
    )

    meshes["SSM/BayFoil"] = ("MatNoblSilverFoil", bay_foil)
    meshes["SSM/BayRadiators"] = ("MatRadiatorWhite", bay_rad)
    meshes["SSM/BayCovers"] = ("MatGoldKapton", bay_kapton)
    meshes["SSM/BayLouvers"] = ("MatDarkAnodized", bay_louvers)
    meshes["SSM/EvaHandrails"] = ("MatHandrailGold", bay_rails)


def lip_y_at_z(z: float) -> float:
    """Slanted optical aperture lip profile: y = 12.60 m at -Z up to y = 13.20 m at +Z."""
    return 12.90 + 0.30 * max(-1.0, min(1.0, z / 1.525))


def build_forward_shell(meshes: dict[str, tuple[str, TriMesh]]) -> None:
    """Builds TaperCollar, LightShield (slanted lip), MagneticTorquers, OTA Baffles & Mirrors."""
    # 1. TaperCollar (y = 6.90..7.20 m, R 2.135 -> 1.525 m)
    taper = TriMesh()
    add_quilted_cylinder(
        taper,
        6.90,
        7.20,
        2.135,
        1.525,
        segs_u=48,
        segs_v=6,
        offset_fn=lambda t, y: nobl_offset(t, y, 6.90, 7.20, n_u=12, n_v=2, amp=0.004),
        cap_bottom=True,
        cap_top=False,
    )
    meshes["ForwardShell/TaperCollar"] = ("MatNoblSilverFoil", taper)

    taper_kapton = TriMesh()
    add_quilted_cylinder(
        taper_kapton,
        7.15,
        7.28,
        1.535,
        1.535,
        segs_u=48,
        segs_v=4,
        offset_fn=lambda t, y: kapton_offset(t, y, 0.0035),
    )
    meshes["ForwardShell/TaperKapton"] = ("MatGoldKapton", taper_kapton)

    # 2. Hollow LightShield (D_out = 3.05 m, D_in = 2.75 m) with slanted lip y=12.60..13.20 m
    shield = TriMesh()
    segs_u, segs_v = 48, 24
    add_quilted_cylinder(
        shield,
        7.20,
        13.20,
        1.525,
        1.525,
        segs_u=segs_u,
        segs_v=segs_v,
        offset_fn=lambda t, y: nobl_offset(t, y, 7.20, 12.60, n_u=12, n_v=6, amp=0.006),
        y_top_fn=lambda t: lip_y_at_z(1.525 * math.sin(t)),
        flip_winding=False,
    )
    # Inner wall (from y=7.20 up to slanted lip)
    add_quilted_cylinder(
        shield,
        7.20,
        13.20,
        1.375,
        1.375,
        segs_u=segs_u,
        segs_v=8,
        offset_fn=lambda _t, _y: 0.0,
        y_top_fn=lambda t: lip_y_at_z(1.375 * math.sin(t)) - 0.02,
        flip_winding=True,
    )
    # Beveled annular lip bridging r=1.375 to r=1.525 around the slanted aperture opening
    for i in range(segs_u):
        a0 = 2.0 * math.pi * i / segs_u
        a1 = 2.0 * math.pi * (i + 1) / segs_u
        c0, s0 = math.cos(a0), math.sin(a0)
        c1, s1 = math.cos(a1), math.sin(a1)
        po0 = (1.525 * c0, lip_y_at_z(1.525 * s0), 1.525 * s0)
        po1 = (1.525 * c1, lip_y_at_z(1.525 * s1), 1.525 * s1)
        pi0 = (1.375 * c0, lip_y_at_z(1.375 * s0) - 0.02, 1.375 * s0)
        pi1 = (1.375 * c1, lip_y_at_z(1.375 * s1) - 0.02, 1.375 * s1)
        shield.add_quad(pi0, pi1, po1, po0)
        # Bottom ring at y=7.20 connecting inner wall to taper
        bi0 = (1.375 * c0, 7.20, 1.375 * s0)
        bi1 = (1.375 * c1, 7.20, 1.375 * s1)
        bo0 = (1.525 * c0, 7.20, 1.525 * s0)
        bo1 = (1.525 * c1, 7.20, 1.525 * s1)
        shield.add_quad(bi0, bo0, bo1, bi1)
    meshes["ForwardShell/LightShield"] = ("MatNoblSilverFoil", shield)

    # 3. 4 Axial Magnetic Torquer Bars strapped externally around ForwardShell (45, 135, 225, 315 deg)
    torquers = TriMesh()
    torquer_straps = TriMesh()
    for ang_deg in (45.0, 135.0, 225.0, 315.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        add_tube_between(torquers, (1.575 * ca, 7.55, 1.575 * sa), (1.575 * ca, 10.15, 1.575 * sa), 0.044, segments=12)
        for sy in (7.75, 8.45, 9.25, 9.95):
            add_oriented_box(torquer_straps, (1.56 * ca, sy, 1.56 * sa), rad, (0.0, 1.0, 0.0), tan, 0.062, 0.045, 0.065)
    meshes["ForwardShell/MagneticTorquers"] = ("MatGoldKapton", torquers)
    meshes["ForwardShell/TorquerStraps"] = ("MatTitaniumMachined", torquer_straps)

    # 4. Fluted Matte-Black Interior Main Baffle + 10 annular light-trap rings + Central Baffle + 4-vane Spider
    baffle = TriMesh()
    add_y_annulus(baffle, 3.42, 12.45, 1.345, 1.372, segments=36)
    for by in (4.2, 5.1, 6.0, 6.9, 7.8, 8.7, 9.6, 10.5, 11.4, 12.2):
        add_y_annulus(baffle, by - 0.015, by + 0.015, 1.235, 1.350, segments=36)
    # Central baffle cone protruding forward from primary mirror hole
    add_y_frustum(baffle, 3.35, 0.34, 5.65, 0.23, segments=28, cap_bottom=True, cap_top=True)
    # Secondary mirror baffle shroud + 4 spider vanes
    add_y_frustum(baffle, 7.80, 0.34, 8.58, 0.30, segments=28, cap_bottom=True, cap_top=True)
    add_box(baffle, -1.35, 1.35, 8.05, 8.38, -0.018, 0.018)
    add_box(baffle, -0.018, 0.018, 8.05, 8.38, -1.35, 1.35)
    meshes["ForwardShell/Baffle"] = ("MatOpticalBaffleBlack", baffle)

    # 5. Sculpted Concave 2.4 m Primary Mirror (r = 0.30..1.20 m at y ~ 3.40 m) & Truss Ring
    mirror = TriMesh()
    rings_m, segs_m = 10, 40
    m_pts: list[list[Vec3]] = []
    m_nrms: list[list[Vec3]] = []
    m_uvs: list[list[Vec2]] = []
    for ri in range(rings_m + 1):
        r = 0.30 + 0.90 * (ri / rings_m)
        y_face = 3.36 + 0.08 * ((r - 0.30) / 0.90) ** 2
        slope = 2.0 * 0.08 * (r - 0.30) / (0.90**2)
        rp, rn, ruv = [], [], []
        for si in range(segs_m + 1):
            a = 2.0 * math.pi * (si % segs_m) / segs_m
            ca, sa = math.cos(a), math.sin(a)
            rp.append((r * ca, y_face, r * sa))
            rn.append(vec_norm((-slope * ca, 1.0, -slope * sa)))
            ruv.append((0.5 + 0.4 * r * ca, 0.5 + 0.4 * r * sa))
        m_pts.append(rp)
        m_nrms.append(rn)
        m_uvs.append(ruv)
    add_surface_grid(mirror, m_pts, m_nrms, m_uvs, flip_winding=True)
    # Mirror backing & bevel edge
    add_y_annulus(mirror, 3.28, 3.44, 0.30, 1.20, segments=segs_m)
    meshes["ForwardShell/PrimaryMirror"] = ("MatPrimaryMirror", mirror)

    sec_mirror = TriMesh()
    add_y_frustum(sec_mirror, 7.77, 0.16, 7.81, 0.16, segments=24, cap_bottom=True, cap_top=True)
    meshes["ForwardShell/SecondaryMirror"] = ("MatPrimaryMirror", sec_mirror)

    truss = TriMesh()
    add_y_annulus(truss, 3.28, 3.48, 1.20, 1.35, segments=36)
    for k in range(12):
        ang = math.radians(k * 30.0)
        ca, sa = math.cos(ang), math.sin(ang)
        add_tube_between(truss, (1.18 * ca, 3.42, 1.18 * sa), (1.35 * ca, 3.48, 1.35 * sa), 0.022, segments=8)
    meshes["ForwardShell/MirrorTruss"] = ("MatTitaniumMachined", truss)


def build_aperture_door(meshes: dict[str, tuple[str, TriMesh]]) -> None:
    """Builds closed ApertureDoor sitting flush inside Y <= 13.20 m on slanted lip."""
    # Slanted door seat plane hugs the 12.60..13.20 m slanted lip while staying <= 13.20 m
    def door_y(z: float, r: float) -> float:
        base = 12.89 + 0.28 * max(-1.0, min(1.0, z / 1.525))
        crown = 0.06 * max(0.0, 1.0 - (r / 1.51) ** 2)
        return base + crown

    door = TriMesh()
    rings, segs = 8, 40
    pts_top: list[list[Vec3]] = []
    nrms_top: list[list[Vec3]] = []
    uvs_top: list[list[Vec2]] = []
    pts_bot: list[list[Vec3]] = []
    nrms_bot: list[list[Vec3]] = []

    for ri in range(rings + 1):
        r = 1.505 * (ri / rings)
        rp_t, rn_t, ruv = [], [], []
        rp_b, rn_b = [], []
        for si in range(segs + 1):
            a = 2.0 * math.pi * (si % segs) / segs
            ca, sa = math.cos(a), math.sin(a)
            x, z = r * ca, r * sa
            yt = door_y(z, r)
            yb = 12.87 + 0.28 * max(-1.0, min(1.0, z / 1.525))
            # Analytic normal for yt(x, z)
            dy_dz = 0.28 / 1.525 - (0.12 * z / (1.51**2))
            dy_dx = -(0.12 * x / (1.51**2))
            nt = vec_norm((-dy_dx, 1.0, -dy_dz))
            nb = vec_norm((0.0, -1.0, 0.28 / 1.525))
            rp_t.append((x, yt, z))
            rn_t.append(nt)
            rp_b.append((x, yb, z))
            rn_b.append(nb)
            ruv.append((0.5 + 0.5 * x / 1.51, 0.5 + 0.5 * z / 1.51))
        pts_top.append(rp_t)
        nrms_top.append(rn_t)
        uvs_top.append(ruv)
        pts_bot.append(rp_b)
        nrms_bot.append(rn_b)

    add_surface_grid(door, pts_top, nrms_top, uvs_top, flip_winding=True)
    add_surface_grid(door, pts_bot, nrms_bot, uvs_top, flip_winding=False)
    for si in range(segs):
        mesh_q0, mesh_q1 = pts_bot[-1][si], pts_bot[-1][si + 1]
        mesh_p0, mesh_p1 = pts_top[-1][si], pts_top[-1][si + 1]
        door.add_quad(mesh_q0, mesh_p0, mesh_p1, mesh_q1)
    meshes["ApertureDoor/DoorLeaf"] = ("MatNoblSilverFoil", door)

    # Internal stiffening ribs on -Y underside of door
    ribs = TriMesh()
    for k in range(8):
        a = 2.0 * math.pi * k / 8.0
        ca, sa = math.cos(a), math.sin(a)
        p0 = (0.18 * ca, 12.85 + 0.28 * (0.18 * sa / 1.525), 0.18 * sa)
        p1 = (1.38 * ca, 12.85 + 0.28 * (1.38 * sa / 1.525), 1.38 * sa)
        add_tube_between(ribs, p0, p1, 0.018, segments=8)
    meshes["ApertureDoor/DoorInnerRibs"] = ("MatDarkAnodized", ribs)

    # Perimeter gold Kapton seal + twin hinge housings at (0, 13.05, 1.525)
    seal = TriMesh()
    for si in range(segs):
        a0 = 2.0 * math.pi * si / segs
        a1 = 2.0 * math.pi * (si + 1) / segs
        c0, s0 = math.cos(a0), math.sin(a0)
        c1, s1 = math.cos(a1), math.sin(a1)
        y0_b = 12.86 + 0.28 * s0
        y1_b = 12.86 + 0.28 * s1
        add_tube_between(seal, (1.49 * c0, y0_b + 0.02, 1.49 * s0), (1.49 * c1, y1_b + 0.02, 1.49 * s1), 0.030, segments=8, cap=False)
    for hx in (-0.42, 0.42):
        add_box(seal, hx - 0.11, hx + 0.11, 13.00, 13.10, 1.46, 1.57)
    meshes["ApertureDoor/DoorGoldSeal"] = ("MatGoldKapton", seal)

    latch = TriMesh()
    add_box(latch, -0.14, 0.14, 12.56, 12.66, -1.55, -1.46)
    for hx in (-0.42, 0.42):
        add_tube_between(latch, (hx - 0.09, 13.05, 1.525), (hx + 0.09, 13.05, 1.525), 0.028, segments=10)
    meshes["ApertureDoor/DoorLatch"] = ("MatTitaniumMachined", latch)


def build_solar_array_wing(meshes: dict[str, tuple[str, TriMesh]], side: str, sign_x: float) -> None:
    """Builds a post-SM4 SA3 rigid bi-fold GaAs wing with cropped corners, truss rails & busbars."""
    boom = TriMesh()
    frame = TriMesh()
    panel = TriMesh()
    busbars = TriMesh()

    # SADM drive collar & central backbone spar + V-shaped deployment yoke
    add_tube_between(boom, (sign_x * 2.25, 6.20, 0.0), (sign_x * 2.45, 6.20, 0.0), 0.125, segments=16)
    add_tube_between(boom, (sign_x * 2.42, 6.20, 0.0), (sign_x * 9.33, 6.20, 0.0), 0.038, segments=12)
    add_tube_between(boom, (sign_x * 2.38, 6.20, 0.0), (sign_x * 2.86, 5.26, 0.0), 0.034, segments=10)
    add_tube_between(boom, (sign_x * 2.38, 6.20, 0.0), (sign_x * 2.86, 7.14, 0.0), 0.034, segments=10)

    # Wing outer octagon (cropped/chamfered corners): |x| = 2.82..9.35, y = 4.90..7.50
    x_in, x_out = 2.82, 9.35
    ch_in, ch_out = 0.26, 0.34
    y_bot, y_top = 4.90, 7.50
    poly_raw = [
        (sign_x * (x_in + ch_in), y_bot),
        (sign_x * (x_out - ch_out), y_bot),
        (sign_x * x_out, y_bot + ch_out),
        (sign_x * x_out, y_top - ch_out),
        (sign_x * (x_out - ch_out), y_top),
        (sign_x * (x_in + ch_in), y_top),
        (sign_x * x_in, y_top - ch_in),
        (sign_x * x_in, y_bot + ch_in),
    ]
    # Perimeter truss frame rails along all 8 edges + central bi-fold hinge bar
    for i in range(len(poly_raw)):
        x0, y0 = poly_raw[i]
        x1, y1 = poly_raw[(i + 1) % len(poly_raw)]
        add_tube_between(frame, (x0, y0, 0.0), (x1, y1, 0.0), 0.028, segments=8)
    x_mid = sign_x * 0.5 * (x_in + x_out)
    add_tube_between(frame, (x_mid, y_bot - 0.01, 0.0), (x_mid, y_top + 0.01, 0.0), 0.030, segments=8)

    # 8 segmented GaAs PV sub-modules (4 columns x 2 rows) with chamfered outer/inner corner tiles
    cols = [
        (2.86, 4.42),
        (4.48, 6.03),
        (6.13, 7.68),
        (7.74, 9.30),
    ]
    rows = [
        (4.94, 6.16),
        (6.24, 7.46),
    ]
    for ci, (ax0, ax1) in enumerate(cols):
        for ri, (ay0, ay1) in enumerate(rows):
            pts_xy: list[Vec2] = []
            # Apply corner chamfer on outer/inner extreme tiles
            if ci == 0 and ri == 0:
                pts_xy = [(ax0 + ch_in, ay0), (ax1, ay0), (ax1, ay1), (ax0, ay1), (ax0, ay0 + ch_in)]
            elif ci == 0 and ri == 1:
                pts_xy = [(ax0, ay0), (ax1, ay0), (ax1, ay1), (ax0 + ch_in, ay1), (ax0, ay1 - ch_in)]
            elif ci == 3 and ri == 0:
                pts_xy = [(ax0, ay0), (ax1 - ch_out, ay0), (ax1, ay0 + ch_out), (ax1, ay1), (ax0, ay1)]
            elif ci == 3 and ri == 1:
                pts_xy = [(ax0, ay0), (ax1, ay0), (ax1, ay1 - ch_out), (ax1 - ch_out, ay1), (ax0, ay1)]
            else:
                pts_xy = [(ax0, ay0), (ax1, ay0), (ax1, ay1), (ax0, ay1)]
            signed_xy = [(sign_x * x, y) for x, y in pts_xy]
            if sign_x < 0:
                signed_xy.reverse()
            add_prism_extrusion_z(panel, signed_xy, -0.014, 0.014)

            # Silver busbar cross-traces over each cell sub-module
            cx_tile = sign_x * 0.5 * (ax0 + ax1)
            for bx in (ax0 + 0.45 * (ax1 - ax0), ax0 + 0.72 * (ax1 - ax0)):
                xmin, xmax = sorted((sign_x * bx - 0.008, sign_x * bx + 0.008))
                add_box(busbars, xmin, xmax, ay0 + 0.05, ay1 - 0.05, -0.017, 0.017)
            cy_tile = 0.5 * (ay0 + ay1)
            xmin, xmax = sorted((sign_x * (ax0 + 0.12), sign_x * (ax1 - 0.12)))
            add_box(busbars, xmin, xmax, cy_tile - 0.008, cy_tile + 0.008, -0.017, 0.017)
            # Sub-panel edge busbar rib
            xmin, xmax = sorted((cx_tile - 0.010, cx_tile + 0.010))
            add_box(busbars, xmin, xmax, ay0 + 0.03, ay1 - 0.03, -0.016, 0.016)

    meshes[f"SolarArrays/{side}/Boom"] = ("MatTitaniumMachined", boom)
    meshes[f"SolarArrays/{side}/Frame"] = ("MatTitaniumMachined", frame)
    meshes[f"SolarArrays/{side}/Panel"] = ("MatSolarCellGaAs", panel)
    meshes[f"SolarArrays/{side}/Busbars"] = ("MatSolarBusbarSilver", busbars)


def build_hga(meshes: dict[str, tuple[str, TriMesh]], side: str, sign_z: float) -> None:
    """Builds articulated HGA boom, gimbal Kapton wrap, parabolic dish & 3-strut feed tripod."""
    boom = TriMesh()
    gimbal_kapton = TriMesh()
    dish = TriMesh()
    feed = TriMesh()

    # Articulated boom along ±Z at y = 6.10 m
    add_tube_between(boom, (0.0, 6.10, sign_z * 2.12), (0.0, 6.10, sign_z * 3.04), 0.048, segments=14)
    add_tube_between(boom, (0.0, 6.10, sign_z * 2.98), (0.0, 6.10, sign_z * 3.12), 0.072, segments=14)
    add_tube_between(boom, (0.0, 6.10, sign_z * 3.10), (0.0, 6.10, sign_z * 3.92), 0.044, segments=14)
    add_tube_between(boom, (0.0, 6.10, sign_z * 3.88), (0.0, 6.10, sign_z * 4.04), 0.088, segments=14)

    # Gold Kapton thermal boots around root & dish gimbals
    add_tube_between(gimbal_kapton, (0.0, 6.10, sign_z * 2.15), (0.0, 6.10, sign_z * 2.34), 0.078, segments=14)
    add_tube_between(gimbal_kapton, (0.0, 6.10, sign_z * 3.82), (0.0, 6.10, sign_z * 3.99), 0.095, segments=14)

    # Parabolic dish (D = 1.29 m -> R = 0.645 m, depth = 0.18 m, vertex at |z| = 4.02, rim at |z| = 4.20)
    z_vertex = sign_z * 4.02
    add_parabolic_dish_z(dish, (0.0, 6.10, z_vertex), 0.645, 0.18, sign_z, rings=12, segments=36)

    # 3-strut feed-horn tripod + central Cassegrain subreflector housing (tip at |z| = 4.38 m)
    z_feed = sign_z * 4.35
    add_tube_between(feed, (0.0, 6.10, z_vertex), (0.0, 6.10, z_vertex + sign_z * 0.14), 0.045, segments=12)
    add_tube_between(feed, (0.0, 6.10, z_feed - sign_z * 0.05), (0.0, 6.10, z_feed + sign_z * 0.03), 0.072, segments=16)
    for k in range(3):
        a = math.radians(k * 120.0 + 30.0)
        r_strut = 0.44
        z_anchor = z_vertex + sign_z * 0.18 * (r_strut / 0.645) ** 2
        p_dish = (r_strut * math.cos(a), 6.10 + r_strut * math.sin(a), z_anchor)
        p_sub = (0.055 * math.cos(a), 6.10 + 0.055 * math.sin(a), z_feed - sign_z * 0.01)
        add_tube_between(feed, p_dish, p_sub, 0.013, segments=8)

    meshes[f"HGA/{side}/Boom"] = ("MatTitaniumMachined", boom)
    meshes[f"HGA/{side}/GimbalKapton"] = ("MatGoldKapton", gimbal_kapton)
    meshes[f"HGA/{side}/Dish"] = ("MatRadiatorWhite", dish)
    meshes[f"HGA/{side}/Feed"] = ("MatDarkAnodized", feed)


def build_meshes() -> dict[str, tuple[str, TriMesh]]:
    meshes: dict[str, tuple[str, TriMesh]] = {}
    build_scm(meshes)
    build_aft_shroud(meshes)
    build_ssm(meshes)
    build_forward_shell(meshes)
    build_aperture_door(meshes)
    build_solar_array_wing(meshes, "Port", -1.0)
    build_solar_array_wing(meshes, "Starboard", +1.0)
    build_hga(meshes, "PlusZ", +1.0)
    build_hga(meshes, "MinusZ", -1.0)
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


def emit_material(
    name: str,
    diffuse: Vec3,
    metallic: float,
    roughness: float,
    emissive: Vec3 | None = None,
) -> str:
    lines = [
        f'        def Material "{name}"',
        "        {",
        f"            token outputs:surface.connect = </HST/Materials/{name}/PreviewSurface.outputs:surface>",
        "",
        '            def Shader "PreviewSurface"',
        "            {",
        '                uniform token info:id = "UsdPreviewSurface"',
        f"                color3f inputs:diffuseColor = {fmt_vec3(diffuse)}",
    ]
    if emissive is not None:
        lines.append(f"                color3f inputs:emissiveColor = {fmt_vec3(emissive)}")
    lines.extend(
        [
            f"                float inputs:metallic = {fmt_f(metallic)}",
            f"                float inputs:roughness = {fmt_f(roughness)}",
            "                token outputs:surface",
            "            }",
            "        }",
        ]
    )
    return "\n".join(lines)


def generate_usda() -> tuple[str, dict[str, tuple[str, TriMesh]]]:
    meshes = build_meshes()
    materials: list[tuple[str, Vec3, float, float, Vec3 | None]] = [
        ("MatNoblSilverFoil", (0.76, 0.79, 0.83), 0.90, 0.25, None),
        ("MatGoldKapton", (0.86, 0.58, 0.10), 0.90, 0.28, None),
        ("MatRadiatorWhite", (0.88, 0.90, 0.92), 0.04, 0.55, None),
        ("MatTitaniumMachined", (0.64, 0.67, 0.71), 0.84, 0.34, None),
        ("MatDarkAnodized", (0.14, 0.16, 0.19), 0.65, 0.45, None),
        ("MatSolarCellGaAs", (0.03, 0.09, 0.28), 0.42, 0.15, None),
        ("MatSolarBusbarSilver", (0.78, 0.82, 0.86), 0.92, 0.20, None),
        ("MatOpticalBaffleBlack", (0.02, 0.02, 0.025), 0.05, 0.90, None),
        ("MatPrimaryMirror", (0.88, 0.92, 0.96), 0.97, 0.05, None),
        ("MatHandrailGold", (0.92, 0.72, 0.14), 0.30, 0.40, None),
        ("MatRetroreflectorGlass", (0.80, 0.92, 1.0), 0.25, 0.05, (0.06, 0.10, 0.16)),
        ("MatScmWhiteThermal", (0.86, 0.87, 0.89), 0.12, 0.38, None),
        ("MatScmMachinedAl", (0.72, 0.74, 0.77), 0.78, 0.32, None),
        ("MatOptTargetBlack", (0.03, 0.03, 0.035), 0.02, 0.70, None),
        ("MatOptTargetWhite", (0.95, 0.96, 0.97), 0.02, 0.55, None),
        ("MatSilverMliFoil", (0.82, 0.84, 0.87), 0.88, 0.24, None),
        ("MatOpticalGlass", (0.80, 0.92, 1.0), 0.25, 0.05, (0.06, 0.10, 0.16)),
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
    for m_name, diff, met, rough, emissive in materials:
        out.append(emit_material(m_name, diff, met, rough, emissive))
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
        ]
    )
    for prim in (
        "CaptureRing",
        "StrikerPlates",
        "RingFastenerBores",
        "GuidePetals",
        "GuidePetalRibs",
        "OuterRing",
        "BerthingClamps",
        "BerthingClampHardware",
        "SilverMliBox",
        "HarnessRouting",
        "OpticalTargetBridge",
        "OpticalTarget",
        "OpticalTargetWhite",
        "RnsRetroreflectors",
        "RnsPrisms",
        "AftBulkheadDetails",
        "AftBulkheadVents",
        "AftBulkheadKapton",
        "AftBulkheadConduit",
    ):
        out.append(emit_mesh(prim, *meshes[f"SCM/{prim}"], "        "))
    out.extend(["    }", ""])

    # /HST/AftShroud
    out.append('    def Xform "AftShroud"')
    out.append("    {")
    for prim in (
        "Hull",
        "AxialBays",
        "BayHardware",
        "AscsRadiator",
        "FhstHousings",
        "FhstBaffles",
        "GrFixtures",
        "GrFixturePins",
        "EvaHandrails",
        "KaptonTrim",
    ):
        out.append(emit_mesh(prim, *meshes[f"AftShroud/{prim}"], "        "))
    out.extend(["    }", ""])

    # /HST/SSM
    out.append('    def Xform "SSM"')
    out.append("    {")
    for prim in ("EquipmentSection", "BayFoil", "BayRadiators", "BayCovers", "BayLouvers", "EvaHandrails"):
        out.append(emit_mesh(prim, *meshes[f"SSM/{prim}"], "        "))
    out.extend(["    }", ""])

    # /HST/ForwardShell
    out.append('    def Xform "ForwardShell"')
    out.append("    {")
    for prim in (
        "TaperCollar",
        "TaperKapton",
        "LightShield",
        "MagneticTorquers",
        "TorquerStraps",
        "Baffle",
        "PrimaryMirror",
        "SecondaryMirror",
        "MirrorTruss",
    ):
        out.append(emit_mesh(prim, *meshes[f"ForwardShell/{prim}"], "        "))
    out.extend(["    }", ""])

    # /HST/ApertureDoor
    out.extend(
        [
            '    def Xform "ApertureDoor"',
            "    {",
            "        double3 xformOp:translate:pivot = (0, 13.05, 1.525)",
            "        float xformOp:rotateX:angle = 0",
            '        uniform token[] xformOpOrder = ["xformOp:translate:pivot", "xformOp:rotateX:angle", "!invert!xformOp:translate:pivot"]',
        ]
    )
    for prim in ("DoorLeaf", "DoorInnerRibs", "DoorGoldSeal", "DoorLatch"):
        out.append(emit_mesh(prim, *meshes[f"ApertureDoor/{prim}"], "        "))
    out.extend(["    }", ""])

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
        ]
    )
    for prim in ("Boom", "Frame", "Panel", "Busbars"):
        out.append(emit_mesh(prim, *meshes[f"SolarArrays/Port/{prim}"], "            "))
    out.extend(
        [
            "        }",
            '        def Xform "Starboard"',
            "        {",
            "            double3 xformOp:translate:pivot = (2.25, 6.2, 0)",
            "            float xformOp:rotateX:sada = 0",
            '            uniform token[] xformOpOrder = ["xformOp:translate:pivot", "xformOp:rotateX:sada", "!invert!xformOp:translate:pivot"]',
        ]
    )
    for prim in ("Boom", "Frame", "Panel", "Busbars"):
        out.append(emit_mesh(prim, *meshes[f"SolarArrays/Starboard/{prim}"], "            "))
    out.extend(["        }", "    }", ""])

    # /HST/HGA
    out.extend(
        [
            '    def Xform "HGA"',
            "    {",
            '        def Xform "PlusZ"',
            "        {",
        ]
    )
    for prim in ("Boom", "GimbalKapton", "Dish", "Feed"):
        out.append(emit_mesh(prim, *meshes[f"HGA/PlusZ/{prim}"], "            "))
    out.extend(
        [
            "        }",
            '        def Xform "MinusZ"',
            "        {",
        ]
    )
    for prim in ("Boom", "GimbalKapton", "Dish", "Feed"):
        out.append(emit_mesh(prim, *meshes[f"HGA/MinusZ/{prim}"], "            "))
    out.extend(["        }", "    }", "}", ""])

    return "\n".join(out), meshes


def main() -> None:
    OUT_USDA.parent.mkdir(parents=True, exist_ok=True)
    text, meshes = generate_usda()
    OUT_USDA.write_text(text, encoding="utf-8")
    total_tris = sum(mesh.tri_count() for _, mesh in meshes.values())
    print(f"Wrote {OUT_USDA} ({len(text.encode('utf-8'))} bytes, {len(meshes)} meshes, {total_tris} triangles)")


if __name__ == "__main__":
    main()

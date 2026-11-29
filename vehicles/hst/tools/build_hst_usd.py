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
    u = vec_scale(vec_norm(axis_u), hu)
    v = vec_scale(vec_norm(axis_v), hv)
    w = vec_scale(vec_norm(axis_w), hw)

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
    nu, nv, nw = vec_norm(axis_u), vec_norm(axis_v), vec_norm(axis_w)
    if vec_dot(vec_cross(nu, nv), nw) < 0.0:
        nw = vec_scale(nw, -1.0)
        w = vec_scale(w, -1.0)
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


def build_scm(meshes: dict[str, tuple[str, TriMesh]]) -> None:
    """Builds high-detail STS-125 Soft Capture Mechanism (/HST/SCM)."""
    # 1. OuterRing: D = 1.83 m (R = 0.915 m), chamfered fore/aft Titanium rims + aft bulkhead adapter
    outer = TriMesh()
    add_y_revolved_profile(
        outer,
        [
            (0.775, 0.05),
            (0.895, 0.05),
            (0.915, 0.075),
            (0.915, 0.18),
            (0.875, 0.18),
            (0.875, 0.50),
            (0.915, 0.50),
            (0.915, 0.54),
            (1.340, 0.55),
            (1.340, 0.60),
            (0.775, 0.60),
        ],
        segments=48,
    )
    meshes["SCM/OuterRing"] = ("MatTitaniumMachined", outer)

    # 2. OuterRingGussets: 12 radial structural stiffening gussets & inner flange ribs
    gussets = TriMesh()
    for k in range(12):
        ang = math.radians(k * 30.0)
        ca, sa = math.cos(ang), math.sin(ang)
        rad_dir = (ca, 0.0, sa)
        tan_dir = (-sa, 0.0, ca)
        # Outer radial gusset rib bridging r=0.915..1.28, y=0.14..0.55
        hw = 0.012
        for side in (-1.0, 1.0):
            pass
        p_in_top = (0.912 * ca, 0.55, 0.912 * sa)
        p_out_top = (1.28 * ca, 0.55, 1.28 * sa)
        p_out_mid = (1.02 * ca, 0.34, 1.02 * sa)
        p_in_bot = (0.912 * ca, 0.14, 0.912 * sa)
        off = vec_scale(tan_dir, hw)
        # Build extruded trapezoidal rib: from -tan looking toward +tan, (+rad)x(-Y) = -tan -> CCW is a0->b0->c0->d0
        a0, a1 = vec_sub(p_in_top, off), vec_add(p_in_top, off)
        b0, b1 = vec_sub(p_out_top, off), vec_add(p_out_top, off)
        c0, c1 = vec_sub(p_out_mid, off), vec_add(p_out_mid, off)
        d0, d1 = vec_sub(p_in_bot, off), vec_add(p_in_bot, off)
        gussets.add_quad(a0, b0, c0, d0)
        gussets.add_quad(a1, d1, c1, b1)
        gussets.add_quad(a0, a1, b1, b0)
        gussets.add_quad(b0, b1, c1, c0)
        gussets.add_quad(c0, c1, d1, d0)
        gussets.add_quad(d0, d1, a1, a0)
        # Inner gusset rib between CaptureRing and OuterRing
        add_oriented_box(
            gussets,
            (0.71 * ca, 0.36, 0.71 * sa),
            rad_dir,
            (0.0, 1.0, 0.0),
            tan_dir,
            0.07,
            0.12,
            0.014,
        )
    meshes["SCM/OuterRingGussets"] = ("MatTitaniumMachined", gussets)

    # 3. OuterRingKapton: circumferential crinkled gold Kapton MLI collar (y = 0.18..0.50 m)
    outer_kapton = TriMesh()
    add_quilted_cylinder(
        outer_kapton,
        0.18,
        0.50,
        0.918,
        0.918,
        segs_u=48,
        segs_v=10,
        offset_fn=lambda t, y: kapton_offset(t, y, 0.0045),
        cap_bottom=False,
        cap_top=False,
    )
    meshes["SCM/OuterRingKapton"] = ("MatGoldKapton", outer_kapton)

    # 4. BerthingClamps & BerthingClampCovers: 3 radial clamp jaws gripping aft bulkhead pins (90, 210, 330 deg)
    clamps = TriMesh()
    clamp_covers = TriMesh()
    for ang_deg in (90.0, 210.0, 330.0):
        ang = math.radians(ang_deg)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        up = (0.0, 1.0, 0.0)
        # Main machined titanium clamp housing gripping pin at r=1.38, y=0.54..0.68
        add_oriented_box(clamps, (1.30 * ca, 0.56, 1.30 * sa), rad, up, tan, 0.14, 0.06, 0.085)
        # Dual clamp jaw fingers reaching forward over aft bulkhead berthing pin
        for s_t in (-0.055, 0.055):
            jc = vec_add((1.38 * ca, 0.62, 1.38 * sa), vec_scale(tan, s_t))
            add_oriented_box(clamps, jc, rad, up, tan, 0.075, 0.055, 0.022)
        # Cylindrical berthing pin captured inside the clamp jaws
        p_pin0 = vec_add((1.40 * ca, 0.635, 1.40 * sa), vec_scale(tan, -0.095))
        p_pin1 = vec_add((1.40 * ca, 0.635, 1.40 * sa), vec_scale(tan, +0.095))
        add_tube_between(clamps, p_pin0, p_pin1, 0.022, segments=10)
        # Gold Kapton MLI actuator cover inboard of clamp
        add_oriented_box(clamp_covers, (1.08 * ca, 0.50, 1.08 * sa), rad, up, tan, 0.11, 0.065, 0.095)
    meshes["SCM/BerthingClamps"] = ("MatTitaniumMachined", clamps)
    meshes["SCM/BerthingClampCovers"] = ("MatGoldKapton", clamp_covers)

    # 5. CaptureRing: D = 1.27 m (R = 0.635 m, y = 0.04..0.28 m) + 12 perimeter capture latch housings
    cap_ring = TriMesh()
    add_y_revolved_profile(
        cap_ring,
        [
            (0.555, 0.045),
            (0.620, 0.045),
            (0.635, 0.065),
            (0.635, 0.28),
            (0.555, 0.28),
        ],
        segments=48,
    )
    for k in range(12):
        ang = math.radians(k * 30.0 + 15.0)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        add_oriented_box(cap_ring, (0.615 * ca, 0.12, 0.615 * sa), rad, (0.0, 1.0, 0.0), tan, 0.036, 0.075, 0.032)
    meshes["SCM/CaptureRing"] = ("MatTitaniumMachined", cap_ring)

    # 6. CaptureSeal & MechanismWell (dark anodized elastomer seal + recessed well + actuator struts)
    well = TriMesh()
    # Dark elastomer seal on capture rim
    add_y_annulus(well, 0.038, 0.052, 0.558, 0.592, segments=48)
    # Recessed mechanism well walls and aft closure plate (closing HST aft center cleanly)
    add_y_annulus(well, 0.24, 0.56, 0.555, 0.580, segments=40)
    add_y_annulus(well, 0.16, 0.56, 0.745, 0.778, segments=40)
    add_y_frustum(well, 0.48, 0.775, 0.58, 0.775, segments=40, cap_bottom=True, cap_top=True)
    # Central damper / avionics canister inside well
    add_y_frustum(well, 0.36, 0.26, 0.50, 0.30, segments=24, cap_bottom=True, cap_top=True)
    # 6 radial actuator jackscrew struts inside mechanism well
    for k in range(6):
        ang = math.radians(k * 60.0)
        ca, sa = math.cos(ang), math.sin(ang)
        add_tube_between(well, (0.58 * ca, 0.28, 0.58 * sa), (0.74 * ca, 0.44, 0.74 * sa), 0.020, segments=8)
        add_tube_between(well, (0.29 * ca, 0.42, 0.29 * sa), (0.56 * ca, 0.48, 0.56 * sa), 0.018, segments=8)
    meshes["SCM/MechanismWell"] = ("MatDarkAnodized", well)

    # 7. CaptureHarness: circumferential gold Kapton sensor harness ring around capture ring
    cap_harness = TriMesh()
    add_quilted_cylinder(
        cap_harness,
        0.19,
        0.27,
        0.642,
        0.642,
        segs_u=40,
        segs_v=4,
        offset_fn=lambda t, y: kapton_offset(t, y, 0.0035),
        cap_bottom=True,
        cap_top=True,
    )
    meshes["SCM/CaptureHarness"] = ("MatGoldKapton", cap_harness)

    # 8. GuidePetals (3 prominent thick beveled inward-slanted LIDS petals at 30, 150, 270 deg down to y=0.0)
    petals = TriMesh()
    wear_strips = TriMesh()
    for k in range(3):
        ang = math.radians(k * 120.0 + 30.0)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        # Petal base anchored on CaptureRing (y=0.25, r=0.618), tip reaching y=0.00 inward at r=0.548
        r_b_out, r_b_in = 0.635, 0.585
        r_t_out, r_t_in = 0.562, 0.520
        hw_b, hw_t = 0.155, 0.092
        bev_t = 0.022

        def pt(r: float, y: float, t_off: float) -> Vec3:
            return (r * ca + t_off * tan[0], y, r * sa + t_off * tan[2])

        # Outer face (with beveled side edges)
        ob0 = pt(r_b_out, 0.25, -hw_b)
        ob1 = pt(r_b_out, 0.25, +hw_b)
        ot1 = pt(r_t_out, 0.015, +hw_t)
        ot0 = pt(r_t_out, 0.015, -hw_t)
        ot_tip0 = pt(r_t_out - 0.014, 0.0, -(hw_t - bev_t))
        ot_tip1 = pt(r_t_out - 0.014, 0.0, +(hw_t - bev_t))
        # Inner face
        ib0 = pt(r_b_in, 0.25, -hw_b * 0.90)
        ib1 = pt(r_b_in, 0.25, +hw_b * 0.90)
        it1 = pt(r_t_in, 0.015, +hw_t * 0.85)
        it0 = pt(r_t_in, 0.015, -hw_t * 0.85)
        it_tip0 = pt(r_t_in + 0.008, 0.0, -(hw_t * 0.85 - bev_t * 0.7))
        it_tip1 = pt(r_t_in + 0.008, 0.0, +(hw_t * 0.85 - bev_t * 0.7))

        # Outer face quads (viewed from outside +rad)
        petals.add_quad(ob0, ob1, ot1, ot0)
        petals.add_quad(ot0, ot1, ot_tip1, ot_tip0)
        # Inner face quads (viewed from inside -rad)
        petals.add_quad(ib0, it0, it1, ib1)
        petals.add_quad(it0, it_tip0, it_tip1, it1)
        # Side bevels
        petals.add_quad(ob0, ot0, it0, ib0)
        petals.add_quad(ot0, ot_tip0, it_tip0, it0)
        petals.add_quad(ob1, ib1, it1, ot1)
        petals.add_quad(ot1, it1, it_tip1, ot_tip1)
        # Tip flat at y=0 & base cap at y=0.25
        petals.add_quad(ot_tip0, ot_tip1, it_tip1, it_tip0)
        petals.add_quad(ob0, ib0, ib1, ob1)

        # Side gusset ribs bracing the outer face down to the capture ring
        for s_t in (-0.095, 0.095):
            g_b0 = pt(r_b_out + 0.032, 0.25, s_t)
            g_t0 = pt(r_t_out * 0.35 + r_b_out * 0.65, 0.14, s_t)
            g_in = pt(r_b_out - 0.01, 0.25, s_t)
            g_off = vec_scale(tan, 0.010)
            petals.add_tri(vec_sub(g_b0, g_off), vec_sub(g_in, g_off), vec_sub(g_t0, g_off))
            petals.add_tri(vec_add(g_b0, g_off), vec_add(g_t0, g_off), vec_add(g_in, g_off))
            petals.add_quad(vec_sub(g_b0, g_off), vec_sub(g_t0, g_off), vec_add(g_t0, g_off), vec_add(g_b0, g_off))

        # Dark anodized inner wear strips (2 strips per petal)
        for s_t in (-0.042, 0.042):
            p_ws_b = pt(r_b_in - 0.004, 0.23, s_t)
            p_ws_t = pt(r_t_in - 0.004, 0.025, s_t * 0.72)
            ws_dir = vec_sub(p_ws_b, p_ws_t)
            ws_len = math.sqrt(vec_dot(ws_dir, ws_dir))
            ws_u = vec_scale(ws_dir, 1.0 / ws_len)
            ws_n = vec_norm(vec_cross(ws_u, tan))
            add_oriented_box(
                wear_strips,
                vec_scale(vec_add(p_ws_b, p_ws_t), 0.5),
                ws_n,
                ws_u,
                tan,
                0.006,
                ws_len * 0.5,
                0.014,
            )
    meshes["SCM/GuidePetals"] = ("MatTitaniumMachined", petals)
    meshes["SCM/GuidePetalWearStrips"] = ("MatDarkAnodized", wear_strips)

    # 9. RnsRetroreflectors: 3 angled multi-prism corner-cube clusters (60, 180, 300 deg)
    retro_housings = TriMesh()
    retro_glass = TriMesh()
    for k in range(3):
        ang = math.radians(k * 120.0 + 60.0)
        ca, sa = math.cos(ang), math.sin(ang)
        rad = (ca, 0.0, sa)
        tan = (-sa, 0.0, ca)
        # Canted slightly outward & aft (-Y)
        aim_y = vec_norm((-0.26 * ca, -0.965, -0.26 * sa))
        aim_r = vec_norm(vec_cross(aim_y, tan))
        base_c = (0.855 * ca, 0.065, 0.855 * sa)
        add_oriented_box(retro_housings, base_c, aim_r, aim_y, tan, 0.048, 0.042, 0.072)
        # 3 corner-cube optical glass prisms mounted on the aft face of each housing
        for t_off in (-0.042, 0.0, 0.042):
            pc = vec_add(vec_add(base_c, vec_scale(aim_y, 0.040)), vec_scale(tan, t_off))
            add_tube_between(
                retro_glass,
                vec_add(pc, vec_scale(aim_y, -0.006)),
                vec_add(pc, vec_scale(aim_y, 0.014)),
                0.016,
                segments=6,
                cap=True,
            )
    meshes["SCM/RnsRetroreflectorHousings"] = ("MatDarkAnodized", retro_housings)
    meshes["SCM/RnsRetroreflectors"] = ("MatRetroreflectorGlass", retro_glass)

    # 10. OpticalTarget (high-contrast white plate + dark crosshair facing -Y at +X)
    opt_plate = TriMesh()
    opt_cross = TriMesh()
    add_box(opt_plate, 0.77, 0.93, 0.032, 0.052, -0.08, 0.08)
    # Dark anodized mounting bracket & raised crosshair + fiducial pin facing -Y
    add_box(opt_cross, 0.79, 0.91, 0.052, 0.14, -0.035, 0.035)
    add_box(opt_cross, 0.785, 0.915, 0.024, 0.034, -0.010, 0.010)
    add_box(opt_cross, 0.840, 0.860, 0.024, 0.034, -0.065, 0.065)
    add_tube_between(opt_cross, (0.85, 0.032, 0.0), (0.85, 0.008, 0.0), 0.011, segments=10)
    meshes["SCM/OpticalTarget"] = ("MatRadiatorWhite", opt_plate)
    meshes["SCM/OpticalTargetCrosshair"] = ("MatDarkAnodized", opt_cross)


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
        "OuterRing",
        "OuterRingGussets",
        "OuterRingKapton",
        "BerthingClamps",
        "BerthingClampCovers",
        "CaptureRing",
        "MechanismWell",
        "CaptureHarness",
        "GuidePetals",
        "GuidePetalWearStrips",
        "RnsRetroreflectorHousings",
        "RnsRetroreflectors",
        "OpticalTarget",
        "OpticalTargetCrosshair",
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

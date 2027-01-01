"""Sheet fabrication in metres. Preserve every point of each shared cut edge."""

import numpy as np
from surfaces import circle, frame, triangles, unit


def fair_rim(points, closed=False, turn_step=.055):
    """Retain measured knots with closer spacing around tight returns, in metres."""
    from surfaces import catmull_rom

    steps = 128
    curve = catmull_rom(points, steps, closed=closed)
    if closed:
        curve = np.vstack((curve, curve[0]))
    chords = np.diff(curve, axis=0)
    lengths = np.linalg.norm(chords, axis=1)
    tangent = chords / lengths[:, None]
    turn = np.linalg.norm(np.diff(tangent, axis=0), axis=1)
    end = np.linalg.norm(tangent[0] - tangent[-1]) if closed else 0
    turn = (np.r_[end, turn] + np.r_[turn, end]) / 2
    weight = np.maximum(turn / turn_step, lengths / .007)
    spans = []
    for i in range(0, len(weight), steps):
        cost = np.r_[0., np.cumsum(weight[i:i + steps])]
        u = np.linspace(0., cost[-1], int(np.ceil(cost[-1])), endpoint=False)
        spans.append(np.column_stack([
            np.interp(u, cost, axis) for axis in curve[i:i + steps + 1].T
        ]))
    return np.vstack(spans if closed else spans + [curve[-1]])


def chain(points, pitch=0.06, loop=False):
    """Subdivide runs without changing a bend or rounding off datum points."""
    ends = list(points[1:]) + ([points[0]] if loop else [])
    runs = [
        np.linspace(
            a, b, max(1, int(np.ceil(np.linalg.norm(np.subtract(a, b)) / pitch))), endpoint=False
        )
        for a, b in zip(points, ends)
    ]
    return np.vstack(runs if loop else runs + [points[-1]])


def grid(mesh, rows, reverse=False, wrap=False):
    """Join strips, optionally welding the last column to the first."""
    p = np.asarray(rows)
    idx = np.arange(p.size // 3).reshape(p.shape[:2])
    if wrap:
        idx = np.column_stack((idx, idx[:, 0]))
    f = triangles(idx[:-1, :-1], idx[:-1, 1:], idx[1:, 1:], idx[1:, :-1])
    mesh.add(p, f[:, ::-1] if reverse else f)


def inside(points, ring):
    """Even-odd containment for an array of 2D samples."""
    x, y = points.T
    result = np.zeros(len(x), bool)
    for (a, b), (c, d) in zip(ring, np.roll(ring, 1, axis=0)):
        if b != d:
            result ^= ((b > y) != (d > y)) & (x < a + (y - b) * ((c - a) / (d - b)))
    return result


def cross(a, b):
    return a[..., 0] * b[..., 1] - a[..., 1] * b[..., 0]


def delaunay(uv):
    """Incremental empty-circle triangulation, with a stable tie break for grid points."""
    p = np.vstack((uv, [[-100, -100], [100, -100], [0, 100]]))
    f = np.arange(len(uv), len(p))[None, :]
    for i, o in enumerate(uv):
        a, b, c = (p[f] - o).transpose(1, 0, 2)
        det = (a * a).sum(1) * cross(b, c) + (b * b).sum(1) * cross(c, a)
        cut = det + (c * c).sum(1) * cross(a, b) > 1e-16
        rim = {}
        for u, v, w in f[cut]:
            for j, k in ((u, v), (v, w), (w, u)):
                if (k, j) in rim:
                    del rim[k, j]
                else:
                    rim[j, k] = i
        f = np.vstack((f[~cut], [(j, k, i) for j, k in rim]))
    return f[(f < len(uv)).all(axis=1)]


def recover(uv, faces, edges):
    """Flip crossing interior diagonals until every prescribed boundary is present."""
    links = {}

    def insert(index):
        a, b, c = faces[index]
        for i, j, k in ((a, b, c), (b, c, a), (c, a, b)):
            links[i, j] = index, k

    for index in range(len(faces)):
        insert(index)
    for start, stop in edges:
        if (start, stop) in links or (stop, start) in links:
            continue
        a, b = uv[[start, stop]]
        side = cross(b - a, uv - a)
        for _ in range(100):
            if (start, stop) in links or (stop, start) in links:
                break
            for (i, j), (one, k) in links.items():
                if side[i] * side[j] >= -1e-19 or (j, i) not in links:
                    continue
                two, opposite = links[j, i]
                d = uv[j] - uv[i]
                if cross(d, a - uv[i]) * cross(d, b - uv[i]) >= -1e-19:
                    continue
                line = uv[opposite] - uv[k]
                if cross(line, uv[j] - uv[k]) <= 1e-11 or cross(line, uv[i] - uv[k]) >= -1e-11:
                    continue
                if side[k] * side[opposite] < -1e-19:
                    continue
                del links[i, j], links[j, i]
                faces[one], faces[two] = (k, opposite, j), (opposite, k, i)
                insert(one)
                insert(two)
                break
            else:
                raise ValueError(f"intersecting cuts at {a} to {b}")
        else:
            raise ValueError("could not recover sheet edge")


def patch(mesh, outline, holes=(), axes=(0, 1), flip=False, fill=None, pitch=0.064, guides=(), origin=None, chart_scale=1):
    """Cut holes in a chart, returning the actual triangles used for hardware projection."""
    rings = [np.asarray(r) for r in (outline, *holes)]

    def project(xyz):
        return xyz @ axes if np.ndim(axes) == 2 else xyz[:, axes]

    loops = [project(r) for r in rings]

    def keep(points):
        mask = inside(points, loops[0])
        for hole in loops[1:]:
            mask &= ~inside(points, hole)
        return mask

    edge_ids = []
    offset = 0
    for r in rings:
        idx = np.arange(len(r)) + offset
        edge_ids.extend(zip(idx, np.roll(idx, 1)))
        offset += len(r)
    coords = np.vstack(loops)
    if len(guides):
        guides = np.asarray(guides)
        if not keep(project(guides)).all():
            raise ValueError("guide intersects a cut")
        rings.append(guides)
        coords = np.vstack((coords, project(guides)))
    if fill is not None:
        start = (coords.min(0) if origin is None else np.asarray(origin)) + pitch * 0.5
        end = coords.max(0)
        xy = np.mgrid[start[0] : end[0] : pitch, start[1] : end[1] : pitch].reshape(2, -1).T
        xy = xy[keep(xy)]
        delta = xy[:, None, :] - coords
        xy = xy[(delta * delta).sum(-1).min(1) > (0.62 * pitch) ** 2]
        if len(xy):
            rings.append(np.array([fill(*pt) for pt in xy]))
            coords = np.vstack((coords, xy))
    p = np.vstack(rings)
    # Uniform scaling keeps sub-millimetre arcs above the determinant
    # tolerance without changing the coordinates of the cut.
    faces = delaunay(coords * chart_scale)
    recover(coords, faces, edge_ids)
    a, b, c = coords[faces].transpose(1, 0, 2)
    faces = faces[cross(b - a, c - a) > 1e-12]
    faces = faces[keep(coords[faces].mean(1))]
    if len(faces) != 2 * len(p) - offset - 2 + 2 * len(holes):
        raise ValueError("incomplete sheet or duplicated vertex")
    mesh.add(p, faces[:, ::-1] if flip else faces)


def joint(mesh, outer, inner, normal, depth=0.004):
    """A recessed gasket and two thin edge returns. The paint stops at the cut."""
    a, b = np.asarray(outer), np.asarray(inner)
    for top, bottom in (
        (a, a - normal * depth),
        (a - normal * depth, b - normal * depth),
        (b - normal * depth, b),
    ):
        grid(mesh, [top, bottom], reverse=normal.sum() < 0, wrap=True)


def stud(mesh, p, n, r=0.0058, *, recessed=False):
    """Seat a bevelled head, retaining a visible cross drive even on small screws when requested."""
    # A single drive has several buffers for the cap, well and bevel.
    # Save their original association through the sheet fairing passes.
    start = mesh.count
    _stud(mesh, p, n, r, recessed)
    if not hasattr(mesh, "turned_heads"):
        mesh.turned_heads = []
    mesh.turned_heads.append((start, mesh.count, r, recessed))


def _stud(mesh, p, n, r, recessed):
    if r < 0.004 and not recessed:
        mesh.revolve(p, n, [(-0.002, r), (0.0006, r), (0.0016, 0.7 * r)], 10)
        return
    # The drive well has four tapered arms. Leave a true floor in the recess.
    u, v, w = frame(n)
    c, s = circle(16)
    radial = np.outer(c, u) + np.outer(s, v)
    rise = min(1.0, r / 0.004) * w
    rings = [p + h * rise + k * r * radial for h, k in (
        (-0.0019, 0.99), (0.00065, 1), (0.00165, 0.77), (0.00186, 0.62)
    )]
    cross = radial * np.tile([0.54, 0.28, 0.18, 0.28], 4)[:, None]
    rings.append(p + 0.00185 * rise + r * cross)
    grid(mesh, rings, False, True)
    floor = p + 0.00072 * rise + 0.72 * r * cross
    grid(mesh, [rings[-1], floor], False, True)
    mesh.cap(floor)
    mesh.cap(rings[0][::-1])


class Fasteners:
    """One batch per host. A rolled perimeter and a slight centre depression."""

    def __init__(self, mesh):
        self.mesh = mesh
        self.c, self.s = circle(8)
        i = np.arange(8)
        j = np.roll(i, -1)
        rim = triangles(i, j, j + 8, i + 8)
        self.faces = np.vstack((rim, rim + 8, np.stack((i + 16, j + 16, i * 0 + 24), 1)))

    def flush(self, p, n):
        """Painted countersink with a narrow witness ring at the sheet."""
        u,v,w = frame(n)
        radial = np.outer(self.c,u)+np.outer(self.s,v)
        rings = [p+w*h+r*radial for h,r in (
            (-.00009,.00232),(.00012,.00216),(.00010,.00198)
        )]
        normals = [unit(k*radial+w) for k in (.36,.12,-.055)]
        self.mesh.add(np.vstack((*rings,p+.0001*w)),self.faces,np.vstack((*normals,w)))

    def head(self, p, n, radius=0.00232):
        u, v, w = frame(n)
        radial = np.outer(self.c, u) + np.outer(self.s, v)
        scale = radius / 0.00232
        rings = [p + w * h + r * scale * radial for h, r in (
            (-0.00016, 0.00232), (0.00094, 0.0021), (0.00134, 0.00124)
        )]
        normals = [unit(k * radial + w) for k in (4.1, 1.2, -0.28)]
        self.mesh.add(
            np.vstack((*rings, p + 0.00012 * w)), self.faces, np.vstack((*normals, w))
        )


class Cast:
    """Barycentric placement on indexed triangles, in the host frame."""

    def __init__(self, source, axis=0):
        self.axis = axis
        self.pair = [(axis + 1) % 3, (axis + 2) % 3]
        tri = np.vstack(source.points)[np.vstack(source.faces)]
        basis = (tri[:, 1:] - tri[:, :1])[:, :, self.pair]
        good = abs(np.linalg.det(basis)) > 1e-11
        self.tri = tri[good]
        self.inverse = np.linalg.inv(basis[good])
        self.origins = self.tri[:, 0, self.pair]
        self.normals = np.vstack(source.normals)[np.vstack(source.faces)[good]]
        self.low = self.tri[:, :, self.pair].min(1) - 1e-7
        self.high = self.tri[:, :, self.pair].max(1) + 1e-7

    def seat(self, uv, side):
        candidates = np.flatnonzero(((self.low <= uv) & (self.high >= uv)).all(1))
        bc = np.einsum("ni,nij->nj", uv - self.origins[candidates], self.inverse[candidates])
        weights = np.column_stack((1 - bc.sum(1), bc))
        valid = weights.min(1) >= -1e-6
        if not valid.any():
            raise ValueError(f"empty seat at {uv}, axis {self.axis}")
        ids, weights = candidates[valid], weights[valid]
        points = np.einsum("ij,ijk->ik", weights, self.tri[ids])
        k = np.argmax(side * points[:, self.axis])
        return points[k], unit(weights[k] @ self.normals[ids[k]])

    def point(self, uv, side, offset=0):
        p, _ = self.seat(uv, side)
        p[self.axis] += side * offset
        return p


def pierce(mesh, center, radius, axis, side, hole, *, window=None, other_holes=(), guides=()):
    """Re-panel a local chart around a new cut. Keep the original edge stations."""
    pair = [(axis + 1) % 3, (axis + 2) % 3]
    p = np.vstack(mesh.points)
    f = np.vstack(mesh.faces)
    q = p[f]
    n = np.cross(q[:, 1] - q[:, 0], q[:, 2] - q[:, 0])
    # The affected area includes every touched triangle and its interior vertices.
    delta = (q[:, :, pair] - center) / radius
    pick = ((delta.min(1) < 1) & (delta.max(1) > -1)).all(1) & (n[:, axis] * side > 0)
    if window is not None:
        pick &= window(q)
    edges = {(a, b) for t in f[pick] for a, b in zip(t, np.roll(t, 1))}
    rim = {a: b for a, b in sorted(edges) if (b, a) not in edges}
    i = min(rim)
    outline = []
    while i in rim:
        outline.append(p[i])
        i = rim.pop(i)
    if rim:
        raise ValueError("cut spans multiple panels")
    mesh.faces = [f[~pick]]
    patch(mesh, outline, [hole, *other_holes], pair, side < 0, guides=guides)


def compact(mesh):
    """Remove unused chart points after cutting access hatches."""
    used, remap = np.unique(np.vstack(mesh.faces), return_inverse=True)
    mesh.faces = [remap]
    mesh.points = [np.vstack(mesh.points)[used]]
    mesh.normals = [np.vstack(mesh.normals)[used]]
    mesh.count = len(used)

"""Sections of pressed cabin trim. A rolled lip makes the end polygons concave."""

import numpy as np
from surfaces import triangles, unit, weighted_normals


def end_cap(mesh, rim):
    """Cut convex ears on the aperture plane, keeping the original return edges."""
    n = unit(np.cross(rim, np.roll(rim, -1, axis=0)).sum(axis=0))
    boundary = list(range(len(rim)))
    faces = []
    while len(boundary) > 3:
        for j, mid in enumerate(boundary):
            corner = [boundary[j-1], mid, boundary[(j+1) % len(boundary)]]
            tri = rim[corner]
            edges = np.roll(tri, -1, axis=0) - tri
            if np.cross(edges[0], edges[1]) @ n <= 1.e-12:
                continue
            rest = rim[[k for k in boundary if k not in corner]]
            if ((np.cross(edges, rest[:, None, :] - tri) @ n) >= -1.e-12).all(1).any():
                continue
            faces.append(corner)
            boundary.pop(j)
            break
        else:
            raise ValueError("crossed edge in trim section")
    faces.append(boundary)
    mesh.add(rim, faces)


def section(mesh, rings, *, curved_end=False, openings=None):
    """Sweep a moulding, separating sharp return normals at re-entrant corners."""
    rows = np.array(rings)
    across = np.cross(rows, np.roll(rows, -1, axis=1)).sum(axis=1)
    if np.sum(across * np.gradient(rows.mean(axis=1), axis=0)) < 0:
        rows = rows[:, ::-1]
    indices = np.arange(rows.shape[0]*rows.shape[1]).reshape(rows.shape[:2])
    other = np.roll(indices, -1, axis=1)
    faces = triangles(indices[:-1], other[:-1], other[1:], indices[1:])
    pts = rows.reshape(-1, 3)
    normals = weighted_normals(pts, faces)
    a, b, c = pts[faces].transpose(1, 0, 2)
    flat = unit(np.cross(b-a, c-a))
    # Split the corner at a hard crease if the two adjoining sheets turn
    # through more than the range of a single interpolated vertex normal.
    sharp = (flat[:, None, :]*normals[faces]).sum(axis=2) < .025
    if sharp.any():
        pts = np.vstack((pts, pts[faces[sharp]]))
        normals = np.vstack((normals, flat[np.nonzero(sharp)[0]]))
        faces[sharp] = np.arange(len(normals) - sharp.sum(), len(normals))
    if openings is not None:
        # Keep the normals of the original rolled shoulder. Replace the
        # flat part of the web with a sheet containing the actual holes.
        faces = openings(mesh, pts, faces)
    mesh.add(pts, faces, normals)
    for end in (rows[0, ::-1], rows[-1]):
        if curved_end:
            mesh.cap(end)
        else:
            end_cap(mesh, end)

"""Reseat the door glazing and its two reveals together, preserving the aperture topology."""

import numpy as np
from pxr import Usd, UsdGeom, Vt
from surfaces import unit


def perimeter(side):
    """Door perimeter in 0435, 0457 and 0458. Dimensions are in millimetres."""
    arcs = [
        ((286, 187), (344, 190), (368, 219), (351, 271)),
        ((257, 446), (229, 503), (179, 534), (108, 531)),
        ((-395, 494), (-449, 490), (-484, 459), (-484, 402)),
        ((-484, 212), (-484, 167), (-459, 143), (-412, 148)),
    ]
    rim = []
    for i, arc in enumerate(arcs):
        a, b, c, d = np.array(arc)
        t = np.arange(8)[:, None] / 8
        rim.extend((1-t)**3 * a + 3*t*(1-t)**2 * b + 3*t**2*(1-t) * c + t**3 * d)
        rim.extend(np.linspace(d, arcs[(i + 1) % 4][0], 4, endpoint=False))
    return np.column_stack((np.full(len(rim), 539 * side), rim))[::side] * 0.001


def components(mesh):
    """Find connected parts without assuming the order of the seven glass discs."""
    faces = np.array(mesh.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
    adjacent = {}
    for a, b, c in faces:
        for i, j in ((a, b), (b, c), (c, a)):
            adjacent.setdefault(i, []).append(j)
            adjacent.setdefault(j, []).append(i)
    while adjacent:
        stack = [next(iter(adjacent))]
        found = []
        while stack:
            i = stack.pop()
            if i in adjacent:
                found.append(i)
                stack.extend(adjacent.pop(i))
        yield np.array(sorted(found))


def basis(path):
    """Local frame along an aperture. Keep the thickness of each swept section."""
    n = unit(np.cross(path, np.roll(path, -1, axis=0)).sum(0))
    tangent = unit(np.roll(path, -1, axis=0) - np.roll(path, 1, axis=0))
    inward = unit(np.cross(n, tangent))
    return np.stack((np.cross(inward, n), inward, np.broadcast_to(n, path.shape)), 1)


def windscreen(points, normals):
    """Carry the windscreen, seal and sill together. Preserve the canopy header."""
    # The lower corner falls at y = 502 mm in the opposing 0435/0457 views.
    # Decrease the offset across the sill and up the post. The inverse
    # transpose of the deformation gradient carries the vertex normals.
    delta = np.array([0.0, 0.092, 0.046])
    span = np.array([0.47, 0.37])
    t = np.clip((points[:, 1:] - [0.410, 0.226]) / span, 0, 1)
    keep = 1 - t**2 * (3 - 2 * t)
    grad = -6 * t * (1 - t) * keep[:, ::-1] / span
    normal = normals.copy()
    normal[:, 1:] -= grad * ((normal @ delta) / (1 + grad @ delta[1:]))[:, None]
    return points + keep.prod(axis=1)[:, None] * delta, unit(normal)


def reposition(mesh, count, rims):
    points = np.array(mesh.GetPointsAttr().Get(), float)
    normals = np.array(mesh.GetNormalsAttr().Get(), float)
    for ids in components(mesh):
        x, y, _ = points[ids].mean(0)
        # Only the cross-cabin rubber sweep follows the sill. The short
        # pieces are the backing discs in the fixed ventilation outlets.
        if count is None and mesh.GetPrim().GetName() == "HardRubber" and np.ptp(points[ids, 0]) < 0.9:
            continue
        if y > 0.16:
            p, n = points[ids], normals[ids]
            if count == 6:
                # Keep the grille, its moulded socket and both retaining screws
                # seated at the cabin datum. Only flare the post out to the pane.
                if np.ptp(p[:, 2]) > 0.48:
                    t = np.clip((np.abs(p[:, 0]) - 0.481) / 0.046, 0, 1)
                    # Retain the aft flange against the side reveal, even
                    # where the lower windscreen corner moves forward.
                    sections = p[:, 1].reshape(-1, 22)
                    depth = (sections.max(1, keepdims=True) - sections).reshape(-1)
                    t *= 1 - 0.72 * np.clip((depth - 0.03) / 0.05, 0, 1)
                    outer, _ = windscreen(p, n)
                    points[ids] = p + t[:, None] * (outer - p)
                    faces = np.array(mesh.GetFaceVertexIndicesAttr().Get()).reshape(-1, 3)
                    a, b, c = points[faces].transpose(1, 0, 2)
                    area = np.cross(b - a, c - a)
                    smooth = np.zeros_like(points)
                    for corners in faces.T:
                        np.add.at(smooth, corners, area)
                    normals[ids] = unit(smooth[ids])
            else:
                points[ids], normals[ids] = windscreen(p, n)
            continue
        if count is None or abs(x) < 0.46 or not -0.58 < y < 0.1 or len(ids) < 48:
            continue
        side = 1 if x > 0 else -1
        rim = perimeter(side)
        if count == 0:
            ids, center = ids[:-1], ids[-1]
            rims[side] = points[ids].copy()
            points[center] = rim.mean(0)
            points[ids] = rim
            normals[np.r_[ids, center]] = (side, 0, 0)
        else:
            old = rims[side]
            indices = ids.reshape(len(rim), count)
            matrix = basis(old).transpose(0, 2, 1) @ basis(rim)
            points[indices] = rim[:, None] + (points[indices] - old[:, None]) @ matrix
            normals[indices] = normals[indices] @ matrix
    return points.astype(np.float32), normals.astype(np.float32)


def reseat(stage, detail):
    """Write only vertex attributes to the skin. Use the same points for the metal cut."""
    rims = {}
    for name, count in (
        ("Airframe/CabinGlass", 0), ("Airframe/WindowSurrounds/WhitePaint", 4),
        ("Airframe/WindowSurrounds/DoorSeal", 5), ("Cabin/WindowReveals/DoorSeal", 5),
        ("Cabin/WindowReveals/WindowTaupe", 6), ("Cabin/WindowReveals/WindowRubber", 21),
        ("Cabin/WindowReveals/DoorTrim", 6),
        ("Cabin/WindowReveals/HardRubber", None), ("Cabin/WindowReveals/Shroud", None),
    ):
        path = "/C172/" + name
        source = UsdGeom.Mesh.Get(detail, path)
        points, normals = reposition(source, count, rims)
        overlay = UsdGeom.Mesh(stage.OverridePrim(path))
        overlay.CreatePointsAttr(Vt.Vec3fArray.FromNumpy(points))
        overlay.CreateNormalsAttr(Vt.Vec3fArray.FromNumpy(normals))
        overlay.CreateExtentAttr(Vt.Vec3fArray.FromNumpy(np.array([points.min(0), points.max(0)])))
        if count == 0:
            with Usd.EditContext(detail, detail.GetSessionLayer()):
                source.GetPointsAttr().Set(overlay.GetPointsAttr().Get())


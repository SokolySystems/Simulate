"""Mirror the authored part of usd_aircraft/probe_map.rs for the 172S preflight."""

import numpy as np
from pxr import UsdGeom


def leader_count(points, normals, shared):
    """Count local patches within one part, using glam f32 rounding away from zero."""
    if not shared:
        return len(points)
    values = np.column_stack((points, normals)).astype(np.float32)
    values[:, :3] *= 96
    values[:, 3:] *= 3
    keys = np.copysign(np.floor(np.abs(values).astype(np.float64) + .5), values)
    return len(np.unique(keys.astype(np.int32), axis=0))


def receivers(prim, shared):
    """Return expanded vertex and stored sample counts for one composed mesh."""
    role = prim.GetAttribute("sim:partRole").Get()
    if role not in ("cabin_interior", "cockpit_control", "display_surface"):
        return 0, 0
    if prim.GetAttribute("sim:omitCabinLight").Get() or (
        role == "display_surface" and prim.GetName() == "Screen"
    ):
        return 0, 0
    mesh = UsdGeom.Mesh(prim)
    p = np.asarray(mesh.GetPointsAttr().Get(), dtype=np.float32)
    n = np.asarray(mesh.GetNormalsAttr().Get(), dtype=np.float32)
    transform = np.asarray(mesh.ComputeLocalToWorldTransform(0))[:3, :3]
    scale = np.linalg.norm(transform, axis=1)
    if np.linalg.det(transform) > 0 and scale.max() / scale.min() >= 1.000001:
        p = p * scale.astype(np.float32)
        n = n / scale.astype(np.float32)
        n = n / np.linalg.norm(n, axis=1, keepdims=True)
    return len(p), leader_count(p, n, shared)

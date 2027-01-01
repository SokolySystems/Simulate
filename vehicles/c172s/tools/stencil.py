"""Cut stencil ink along the folds of an XZ panel without changing its artwork."""

import numpy as np


def clip(polygon, axis, bound, sign):
    """Keep the portion of a carrier triangle inside one stencil edge."""
    if not len(polygon):
        return []
    result = []
    a = polygon[-1]
    for b in polygon:
        outside = sign*(b[axis]-bound) > 0.
        if outside != (sign*(a[axis]-bound) > 0.):
            result.append(a + (b-a)*((bound-a[axis])/(b[axis]-a[axis])))
        if not outside:
            result.append(b)
        a = b
    return result


def wrap(carrier, corners, uv, quads, name):
    """Intersect each letter with the facing sheet in a common orthogonal chart."""
    xyz = np.vstack(carrier.points)
    tri = xyz[np.vstack(carrier.faces)]
    a, b, c = tri.transpose(1,0,2)
    tri = tri[np.cross(b-a, c-a)[:,1] < -1e-11]
    origin, second, _, fourth = corners
    planar = [0,2]
    basis = np.array([second-origin, origin-fourth])[:,planar]
    start = fourth[planar]
    st = (tri[:,:,planar]-start) @ np.linalg.inv(basis)
    marked = np.concatenate([st,tri],axis=2)
    low, high = st.min(axis=1), st.max(axis=1)
    points, faces = [], []
    for indices in quads:
        lo = uv[indices].min(axis=0)
        hi = uv[indices].max(axis=0)
        span = hi-lo
        touched = (high>lo).all(axis=1) & (low<hi).all(axis=1)
        area = 0.
        for polygon in marked[touched]:
            for axis in range(2):
                polygon = clip(polygon, axis, lo[axis], -1)
                polygon = clip(polygon, axis, hi[axis], 1)
            if len(polygon) < 3:
                continue
            start_index = len(points)
            for i in range(1, len(polygon)-1):
                a, b, c = polygon[0], polygon[i], polygon[i+1]
                u, v = b-a, c-a
                twice = v[0]*u[1] - v[1]*u[0]
                if twice*abs(np.linalg.det(basis)) < 2.e-10:
                    continue
                if start_index == len(points):
                    points.extend(polygon)
                faces.append((start_index, start_index+i, start_index+i+1))
                area += .5*twice
        if not np.isclose(area, span.prod(), atol=1e-9, rtol=.002):
            raise ValueError(f"{name} letter is not fully supported by its backing")
    points = np.array(points)
    faces = np.array(faces)
    keep, inverse = np.unique(faces.ravel(), return_inverse=True)
    points = points[keep]
    # Preserve the four UV extrema the renderer uses to size the atlas.
    extreme = [np.argmin(np.linalg.norm(points[:,:2]-p,axis=1)) for p in uv[:4]]
    order = extreme + [i for i in range(len(points)) if i not in extreme]
    if len(set(extreme)) != 4:
        raise ValueError(f"{name} ambiguous stencil corners")
    points = points[order]
    points[:,3] -= .00019
    return points[:,2:], np.argsort(order)[inverse.reshape(-1,3)], points[:,:2]

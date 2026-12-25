"""Conforming grids on the painted panel and recesses. Distances in metres."""

import numpy as np
from surfaces import Y, triangles

FRONT = 0.6064
BOTTOM = -0.028
# Face silhouette underneath the carrier. The backing follows it.
EDGE = np.array([
    (0, .305), (.215, .304), (.312, .300), (.374, .292),
    (.416, .274), (.448, .250), (.471, .216), (.482, .188),
])


def stations(low, high, edges):
    """Subdivide between mandatory edges, tightening the first cells at openings."""
    cuts = sorted({low, high, *np.round(edges, 7)})
    if cuts[0] != low or cuts[-1] != high:
        raise ValueError("panel cutout out of bounds")
    out = [low]
    for start, end in zip(cuts, cuts[1:]):
        span = end - start
        if span < .004:
            raise ValueError(f"thin web at {start}, {end}")
        if edges and span > .034:
            first = start + (.015 if start == -.482 else .009)
            last = end - (.015 if end == .482 else .009)
            out.extend(np.linspace(first, last, 1 + round((last - first) / .017)))
        elif span > .021:
            out.extend(np.linspace(start, end, 1 + round(span / .017))[1:-1])
        out.append(end)
    return np.array(out)


def grid(left, right, holes):
    """Map a rectangular lattice onto the arched shoulders outside the apertures."""
    xs = stations(left, right, [x for hole in holes for x in hole[:2]])
    zs = stations(BOTTOM, .305, [z for hole in holes for z in hole[2:]])
    x, z = np.meshgrid(xs, zs)
    keep = np.ones((len(zs) - 1, len(xs) - 1), dtype=bool)
    for a, b, c, d in holes:
        u, v = (x[:-1, :-1] + x[1:, 1:]) / 2, (z[:-1, :-1] + z[1:, 1:]) / 2
        cut = (a < u) & (u < b) & (c < v) & (v < d)
        if not cut.any() or not keep[cut].all():
            raise ValueError("overlapping panel cutouts")
        keep[cut] = False
    # Keep the bores square. Ease the last course into the top edge.
    # On each shoulder, space the top row by arc length. Blend it back
    # to a vertical grid below the curve. The main bore ends at |X|=.367.
    arc = np.r_[0, np.cumsum(np.linalg.norm(np.diff(EDGE, axis=0), axis=1))]
    start = np.interp(.367, EDGE[:, 0], arc)
    t = np.clip((abs(x) - .367) / .115, 0, 1)
    shoulder = np.interp(start + t * (arc[-1] - start), arc, EDGE[:, 0])
    top_x = np.where(t > 0, shoulder, abs(x))
    top = np.interp(top_x, *EDGE.T)
    transition = np.clip((abs(x) - .367) / .060, 0, 1)
    weight = (z - BOTTOM) / (.305 - BOTTOM)
    x += np.sign(x) * (top_x - abs(x)) * np.clip((z - .095) / .21, 0, 1)
    z += (top - .305) * (transition * weight + (1 - transition) * np.clip((z - .277) / .028, 0, 1))

    # Relax the unpierced shoulders. The adjacent fuselage edges need
    # even spacing too, independent of the row heights around the bores.
    outer = abs(xs) > .36701
    for col in (0, -1):
        if outer[col]:
            z[:, col] = np.linspace(BOTTOM, z[-1, col], len(z))
    # The outboard corner follows the inclined screw land. Set the
    # boundary after spacing its vertical stations, before relaxation.
    x += np.clip((x - .376) / .106, 0, 1) * np.interp(
        z, [BOTTOM, .0, .087, .134, .188, .24], [.010, .012, .022, .026, .027, 0.])
    # The upper return overhangs the edge of the lower flange. Follow the
    # seam behind the light in 0397 and 0411, easing back to the rack.
    x += np.clip((x - .367) / .078, 0, 1) * np.interp(
        z, [.12, .17, .188, .211, .232, .2515, .266, .279, .292],
        [0., .011, .010, .022, .033, .031, .024, .011, 0.])
    for _ in range(20):
        for a in (x, z):
            mean = (a[2:, 1:-1] + a[:-2, 1:-1] + a[1:-1, :-2] + a[1:-1, 2:]) / 4
            a[1:-1, 1:-1][:, outer[1:-1]] = mean[:, outer[1:-1]]
    ids = np.arange(x.size).reshape(x.shape)
    corners = [v[keep] for v in (ids[:-1, :-1], ids[:-1, 1:], ids[1:, 1:], ids[1:, :-1])]
    # Choose the shorter diagonal where cells shear along the curved edge.
    a, b, c, d = corners
    planar = np.stack([x.ravel(), z.ravel()], 1)
    flip = np.linalg.norm(planar[a] - planar[c], axis=1) > np.linalg.norm(planar[b] - planar[d], axis=1)
    ordered = [np.where(flip, j, i) for i, j in zip(corners, [b, c, d, a])]
    used, faces = np.unique(triangles(*ordered), return_inverse=True)
    return np.stack([x.ravel()[used], np.zeros(len(used)), z.ravel()[used]], 1), faces


def setback(x, z):
    """Return of the end sheets, relative to the centre rack, in metres."""
    left = .0065 * np.maximum(-x - .190, 0) * np.clip((.091 - z) / .038, 0, 1)
    # At the lower screw row the sheet curves away from the pilot.
    # The legend strip sits on this fold, below the breaker plungers.
    heel = np.interp(x, [-.482, -.277, -.19], [.001, .002, 0.])
    # The outboard end of the breaker tape lies flat. The last
    # three stations turn forward at the joint beside the column.
    heel += np.interp(x, [-.36, -.329, -.282, -.254], [0., .00086, .00092, 0.])
    left += heel * np.clip((.021 - z) / .019, 0., 1.)
    # The starboard sheet steps forward beside the rack. The lower row
    # and the column flange constrain the slope independently of the brow.
    blend = np.clip((.155 - z) / .090, 0, 1)
    shoulder = np.interp(x, [.1717, .172, .182, .422, .482],
                         [0., .00272, .00263, .00058, 0.])
    return left + .053 * np.maximum(x - .172, 0) + shoulder * blend


def extrude(mesh, lattice, front, back, joint_x=None):
    plane, faces = lattice
    plane = plane.copy()
    plane[:, 1] += setback(plane[:, 0], plane[:, 2])
    # Short rolled hem at the base of the radio rack, visible over
    # the power controls. Carry it through to the backing.
    plane[:, 2] -= .0021 * np.clip((.080 - abs(plane[:, 0] - .012)) / .050, 0, 1) * np.clip(
        (BOTTOM + .006 - plane[:, 2]) / .006, 0, 1)
    # The filler below the transponder is narrower than the tray above.
    # Keep the pressed step in depth and ease the joint back to the full
    # rack width under the bezel. The sheet edge in 0411–0413 is X 168.6.
    if joint_x is not None:
        joint = np.isclose(plane[:, 0], joint_x)
        plane[joint, 0] -= .0034 * np.clip((.046 - plane[joint, 2]) / .010, 0, 1)
    # The hidden backing narrows behind the right-hand return, where the
    # glass curves around the sheet. Keep its face and screw plane fixed.
    scale = .045 * np.clip((plane[:, 0] - .420) / .060, 0., 1.) if back > .700 else 0.
    depth = back - np.broadcast_to(scale, len(plane))
    mesh.add(plane + front * Y, faces)
    mesh.add(plane + depth[:, None] * Y, faces[:, ::-1])
    boundary = {}
    for triangle in faces:
        for a, b in zip(triangle, np.roll(triangle, -1)):
            if (b, a) in boundary:
                del boundary[b, a]
            else:
                boundary[a, b] = None
    # The concealed returns are ruled from the pierced face to the
    # back. Their ends already describe the whole extrusion.
    for a, b in boundary:
        edge = plane[[b, a]]
        strip = np.vstack((edge + front * Y, edge + depth[[b, a], None] * Y))
        mesh.add(strip, [(0, 1, 3), (0, 3, 2)])


def build(assembly, path, units):
    """Black rack and grey sheets meet on narrow butt joints on the glass panel."""
    holes = []
    for unit in units.values():
        x, _, z = unit["centre_m"]
        w, h = np.array(unit["cutout_mm"]) * .0005
        holes.append((x - w, x + w, z - h, z + h))
    part = assembly.group(path + "/Fascia")
    bays = [(-.482, .008, "Panel"), (.0083, .1717, "Rack"), (.172, .482, "Panel")]
    if not units:
        bays = [(-.482, .482, "Panel")]
    for left, right, name in bays:
        bores = [hole for hole in holes if left <= hole[0] < right]
        lattice = grid(left, right, bores)
        joint = right if name == "Rack" else left if left > 0 else None
        face = part("Crackle" if name == "Rack" else "Panel", name)
        extrude(face, lattice, FRONT, .614, joint)
        extrude(part("Shroud"), lattice, .614, .703, joint)

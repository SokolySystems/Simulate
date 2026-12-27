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
            out.extend(np.linspace(first, last, 1 + int(np.ceil((last - first) / .016))))
        elif span > .020:
            out.extend(np.linspace(start, end, 1 + int(np.ceil(span / .016)))[1:-1])
        out.append(end)
    return np.array(out)


def sheet_courses(left, right, holes):
    """Set courses through the display openings and conduit sleeves."""
    xs = stations(left, right, [x for hole in holes for x in hole[:2]])
    zs = stations(BOTTOM, .305, [z for hole in holes for z in hole[2:]])
    if right > .367:
        # Horizontal lands through the service plate crease.
        zs = np.r_[np.linspace(BOTTOM,.17,15,endpoint=False),
                   .17, .18, .188, .194, .202, np.linspace(.211,.305,8)]
    if left < -.367:
        # Ease the first line outboard of the main display.
        xs[np.where(xs < -.367)[0][-1]] = -.378
    # Punch both sheets for the sliding leads. Both bores share the
    # same vertical course on the one-piece analogue fascia.
    for centre in (-.231, .2387):
        if not left < centre < right:
            continue
        port = (centre - .0065, centre + .0065, .0085, .0215)
        for lines, limits in ((xs, port[:2]), (zs, port[2:])):
            i = np.searchsorted(lines, np.mean(limits))
            if not holes and lines is xs and centre < 0:
                lines[i-2] = (lines[i-3] + limits[0]) * .5
            lines[i-1:i+1] = limits
            if np.min(np.diff(lines)) < .004:
                raise ValueError("thin web around column fairlead")
        holes = [*holes, port]
    return xs, zs, holes


def grid(left, right, holes):
    """Map a rectangular lattice onto the arched shoulders outside the apertures."""
    xs, zs, holes = sheet_courses(left, right, holes)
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
    z += (top - .305) * (transition * weight + (1 - transition) * np.clip((z - .280) / .025, 0, 1))

    # Relax the unpierced shoulders. The adjacent fuselage edges need
    # even spacing too, independent of the row heights around the bores.
    outer = xs < -.36701
    if outer[0]:
        z[:, 0] = np.linspace(BOTTOM, .232, len(z))
        rim = np.interp(z[:,0], [.083, .125, .156, .188, .21, .232],
                        [.482, .488, .488, .482, .478, .465])
        x[:,0] = -rim
        x[-1,outer] = np.linspace(-.465,-.378,outer.sum())
        z[-1,outer] = np.interp(-x[-1,outer],
            [.374,.416,.450,.465],[.292,.274,.250,.232])
    # Horizontal courses below the light avoid a fan of skinny cells
    # at the lower screw. Retain the exact last aperture edge.
    starboard = xs > .36701
    if starboard.any():
        # Use the outer column for the curved end up to the lamp.
        # From there the top row turns inboard, without collapsing
        # the last cells into a wedge at the crown.
        x[-1,starboard] = np.linspace(.374,.483,starboard.sum())
        z[-1,starboard] = np.interp(x[-1,starboard],
            [.372,.391,.409,.428,.445,.457,.470,.483],
            [.292,.285,.278,.267,.254,.243,.228,.211])
        z[:,-1] = np.linspace(BOTTOM,.211,len(z))
        x[:,-1] = shoulder_edge(z[:,-1])
    free = (outer | starboard)[1:-1]
    for _ in range(20):
        for a in (x, z):
            mean = (a[2:, 1:-1] + a[:-2, 1:-1] + a[1:-1, :-2] + a[1:-1, 2:]) / 4
            a[1:-1, 1:-1][:, free] = mean[:, free]
    if starboard.any():
        # Preserve at least a 14 mm course under the last lamp land. Pure
        # relaxation pinches the two triangles inside this bend.
        z[-2, -2] = min(z[-2, -2], z[-1, -2] - (.015 if left > 0. else .014))
    ids = np.arange(x.size).reshape(x.shape)
    corners = [v[keep] for v in (ids[:-1, :-1], ids[:-1, 1:], ids[1:, 1:], ids[1:, :-1])]
    # Choose the shorter diagonal where cells shear along the curved edge.
    a, b, c, d = corners
    planar = np.stack([x.ravel(), setback(x.ravel(),z.ravel()), z.ravel()], 1)
    flip = np.linalg.norm(planar[a] - planar[c], axis=1) > np.linalg.norm(planar[b] - planar[d], axis=1)
    ordered = [np.where(flip, j, i) for i, j in zip(corners, [b, c, d, a])]
    used, faces = np.unique(triangles(*ordered), return_inverse=True)
    return np.stack([x.ravel()[used], np.zeros(len(used)), z.ravel()[used]], 1), faces


def shoulder_edge(z):
    """Edge through the starboard land and the drawn lip below the flutes."""
    return np.interp(z, [BOTTOM, 0, .087, .134, .170, .180, .188, .202,
                         .211, .226, .24, .2515, .266, .279, .286, .292],
                     [.492, .494, .498, .501, .500, .497, .494, .488,
                      .483, .472, .459, .448, .429, .408, .390, .372])


def setback(x, z):
    """Return of the end sheets, relative to the centre rack, in metres."""
    left = .0065 * np.maximum(-x - .190, 0) * np.clip((.091 - z) / .038, 0, 1)
    # At the lower screw row the sheet curves away from the pilot.
    # The legend strip sits on this fold, below the breaker plungers.
    heel = np.interp(x, [-.482, -.277, -.19], [.001, .002, 0.])
    # The outboard end of the breaker tape lies flat. The last
    # three stations turn forward at the joint beside the column.
    heel += np.interp(x, [-.452, -.395, -.36, -.329, -.282, -.254, -.22, -.117, -.082],
                      [0., .00095, .0015, .0026, .0029, .0021, .0025, .00192, 0.])
    left += heel * np.clip((.021 - z) / .019, 0., 1.)
    # The starboard sheet steps forward beside the rack. The lower row
    # and the column flange constrain the slope independently of the brow.
    blend = np.clip((.155 - z) / .090, 0, 1)
    shoulder = np.interp(x, [.1717, .172, .182, .422, .482],
                         [0., .00272, .00263, .00058, 0.])
    # Form the return in the pierced sheet itself. Only the outer
    # bend rolls aft over the shroud, preserving both drilled lands.
    turn = np.interp(z, [.102, .134, .17, .18, .188, .194, .202, .211, .226, .251, .266, .279, .292],
                     [.001, .011, .014, .014, .016, .019, .022, .024, .025, .025, .024, .021, .005])
    span = np.interp(z, [.18, .194, .206, .226, .251, .266, .277, .292],
                     [.012, .032, .053, .058, .056, .034, .006, .017])
    t = np.clip(1 + (x - shoulder_edge(z)) / span, 0, 1)
    # The lip clears the felt behind the lower screw but leaves the
    # washer plane unbroken. Fade into the round above the label.
    crease = np.interp(z, [.18, .188, .194, .202], [0, 1, 1, 0])
    t = (1-crease)*t + crease*np.clip((x-.480)/.012, 0, 1)
    # A shallow joggle along the lower land carries the screw row.
    # The raised service label shares the turn of the blue plate.
    land = np.interp(x, [.182, .222, .422, .482], [0., .00425, .00425, 0.])
    land *= np.clip((.036-z)/.052, 0, 1)
    seat = np.clip((x-.344)/.071,0,1)*np.interp(
        z,[.002,.06,.105,.145,.18,.205],[0.,.003,.0044,.0049,.0061,0.])
    # Raised land at the top of the column boss. The backing shares
    # this draw so the washer is flush in both 0393 and 0416.
    flange = .00245 * np.exp(-((x-.220)/.014)**2 - ((z-.076)/.018)**2)
    return left + flange - turn*t*t*(3-2*t) + .053 * np.maximum(x - .172, 0) + shoulder * blend - land - seat


def right_return(plane):
    """Fair the glass panel's rolled edge into the lamp and the service strip."""
    x, y, z = plane.T
    shoulder = np.interp(x, [.172, .265, .33, .37, .41, .45], [0, 0, .003, .005, .003, 0])
    margin = shoulder_edge(z) - x
    z += shoulder * np.clip((z-.25)/.035, 0., 1.)
    # One flat sheet through the three screw lands under the diffuser.
    # Confine the return to the cheek behind the service label.
    # Keep the rolled edge behind the end vanes. End the draw within
    # the last course so there is no hollow above the washer.
    cheek = np.clip((margin-.003)/.016, 0, 1)
    cup = np.clip((.041-np.hypot(x-.393, z-.2758))/.022, 0., 1.)
    a = np.clip((z-.176)/.052, 0., 1.) * np.maximum(cheek, cup)
    y += (.0021 + .007*(x-.393) - y) * a*a*(3.-2.*a)
    # Continue the bend under the service strip. Blend between courses
    # instead of tucking the edge abruptly behind the leather cheek.
    t = np.clip((x-.469)/.013, 0., 1.) * np.clip((z-.149)/.022, 0., 1.)
    t *= np.clip((.223-z)/.022, 0., 1.)
    y += (np.interp(z, [.17, .182, .205, .223], [-.003, -.004, -.006, -.009])-y)*t


def extrude(mesh, lattice, front, back, joint_x=None):
    plane, faces = lattice
    plane = plane.copy()
    plane[:, 1] += setback(plane[:, 0], plane[:, 2])
    if joint_x is not None and joint_x > 0.:
        right_return(plane)
    # Bottom crease on the breaker side. The two nylon screw heads
    # end at the seam with the inclined rail (0394, 0408 and 0410).
    lift = .00272 - .00155*np.exp(-((plane[:, 0]+.302)/.085)**4)
    plane[:, 2] += lift * np.clip((-plane[:, 0] - .070)/.100, 0, 1) * np.clip(
        (BOTTOM+.008-plane[:, 2])/.008, 0, 1)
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
    depth = np.full(len(plane), back)
    mesh.add(plane + front * Y, faces)
    if joint_x is not None and joint_x > 0.:
        # Normals on the broad flat land stop at the pressed shoulder.
        n = mesh.normals[-1]
        flat = (plane[:, 2] > .225) & (plane[:, 0] < shoulder_edge(plane[:, 2])-.006)
        n[flat] = np.array([.007, -1., 0.])/np.hypot(1., .007)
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
        extrude(part("Shroud"), lattice, .614, .620, joint)

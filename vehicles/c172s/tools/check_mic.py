"""Check the swept hand microphone cord and the two spring seats in the composed 172S."""

import numpy as np

from cabin_stations import PANEL_FRAME, to_survey
from check_pedestal import PANEL, clipped, minimum_radius


def dot(a, b):
    return np.sum(a*b, axis=-1)


def segments(a, b, c, d):
    """Shortest distances between corresponding pairs of closed line segments."""
    def end_to_edge(p, x, e):
        delta = x-p
        k = np.clip(-dot(e, delta)/np.maximum(dot(e, e), 1.e-20), 0., 1.)
        return np.linalg.norm(delta+k[:, None]*e, axis=1)

    u, v, w = b-a, d-c, a-c
    n = np.cross(u, v)
    area = dot(n, n)
    s = dot(np.cross(v, w), n)/np.maximum(area, 1e-18)
    t = dot(np.cross(u, w), n)/np.maximum(area, 1e-18)
    interior = (area > 1e-18) & (s >= 0.) & (s <= 1.) & (t >= 0.) & (t <= 1.)
    gap = np.where(interior, abs(dot(n, w))/np.sqrt(np.maximum(area, 1e-18)), np.inf)
    return np.minimum.reduce([gap, end_to_edge(a, c, v), end_to_edge(b, c, v),
                              end_to_edge(c, a, u), end_to_edge(d, a, u)])


def edge_to_face(p, q, a, b, c):
    """Intersections and the projected first endpoint. Perimeter is tested separately."""
    e, f, d = b-a, c-a, p-a
    n = np.cross(e, f)
    area = dot(n, n)

    def inside(r):
        u = dot(np.cross(r, f), n)
        v = dot(np.cross(e, r), n)
        return (u >= 0.) & (v >= 0.) & (u + v <= area)

    denom = dot(n, p-q)
    t = dot(n, d) / np.where(abs(denom) > 1.e-12, denom, 1.)
    hit = (abs(denom) > 1.e-12) & (t >= 0.) & (t <= 1.) & inside(d + t[:, None]*(q-p))
    distance = np.where(inside(d), abs(dot(n, d))/np.maximum(np.sqrt(area), 1.e-12), np.inf)
    return np.where(hit, 0., distance)


def nearest(left, right, reach=1.):
    """Test all Voronoi features of nearby triangles, in mm."""
    lower = right.min(axis=1) - reach
    upper = right.max(axis=1) + reach
    pairs = np.ones((len(left), len(right)), dtype=bool)
    for i in range(3):
        pairs &= (left[:, :, i].min(axis=1)[:, None] <= upper[:, i])
        pairs &= (left[:, :, i].max(axis=1)[:, None] >= lower[:, i])
    a, b = np.nonzero(pairs)
    if not len(a):
        return np.inf
    first, second = left[a].transpose(1, 0, 2), right[b].transpose(1, 0, 2)
    edges = lambda tri: zip(tri, np.roll(tri, -1, axis=0), strict=True)
    distances = []
    for p, q in edges(first):
        distances.append(edge_to_face(p, q, *second))
        for r, s in edges(second):
            distances.append(segments(p, q, r, s))
    for r, s in edges(second):
        distances.append(edge_to_face(r, s, *first))
    return np.min(distances)


def turns(points, radius=2.23, label="mic"):
    """Bound non-local self-contact and folding in the eight-sided swept tube."""
    # Each end has an independent hard rim and a centre vertex.
    rings = points[:-18].reshape(-1, 8, 3)
    path = rings.mean(axis=1)
    sizes = np.linalg.norm(rings-path[:, None], axis=2)
    if not np.allclose(sizes, radius, atol=.001):
        raise ValueError(f"{label} cord cross section")
    d = np.diff(path, axis=0)
    spans = np.linalg.norm(d, axis=1)
    if spans.min() <= .01:
        raise ValueError(f"doubled {label} cord station")
    tangent = d/spans[:, None]
    angles = np.arccos(np.clip(dot(tangent[:-1], tangent[1:]), -1., 1.))
    slope = np.tan(.5*angles)
    # The two mitre planes cannot meet inside a tube of the swept radius.
    if (spans - sizes.max()*(np.r_[0., slope]+np.r_[slope, 0.])).min() <= 0.:
        raise ValueError(f"folded {label} cord")
    # Compare whole segments more than a half circumference apart.
    run = np.r_[0., np.cumsum(spans)]
    i, j = np.triu_indices(len(spans), 2)
    diam = 2.*sizes.max()
    distinct = run[j]-run[i+1] > np.pi*sizes.max()
    close = np.linalg.norm(path[i]-path[j], axis=1) < diam+spans[i]+spans[j]+4.
    i, j = i[distinct & close], j[distinct & close]
    if len(i) == 0:
        raise ValueError("missing helix")
    gap = segments(path[i], path[i+1], path[j], path[j+1]).min() - diam
    if not gap > .025:
        raise ValueError(f"{label} turns only {gap:.4f} mm apart")
    return gap, run[-1]


def verify(meshes, points):
    """Inspect mounted and lifted poses, including the red fuel shutoff beside the loop."""
    def read(*names):
        return 1e3*(to_survey(np.vstack([meshes[PANEL+n] for n in names])) - PANEL_FRAME)

    gap, length = turns(1e3*(to_survey(points)-PANEL_FRAME))
    if PANEL+"Microphone" not in meshes:
        print(f"mic lifted, gap between turns {gap:.3f} mm")
        return
    if not 2560. < length < 2680.:
        raise ValueError(f"unexpected microphone cord length {length:.1f} mm")
    seats = read("Cradle")
    grip = read("Microphone", "MicSeam", "MicInlay")
    mask = seats[:, :, 0].mean(axis=1) < 36.
    pads = [nearest(grip, seats[side]) for side in (mask, ~mask)]
    if not all(.012 < pad < .15 for pad in pads):
        raise ValueError(f"check mic spring bearing gaps {pads}")
    cord = read("MicCable")[:, :, [1, 0, 2]] - [0., 35.7, -404.76]
    knob = read("FuelShutoff", "ShutoffCore", "ShutoffSeat", "ShutoffNut", "ShutoffStem")
    y = knob[:, :, 1]
    radius = np.hypot(knob[:, :, 0]-35.7, knob[:, :, 2]+404.76).max()
    radial = minimum_radius(clipped(cord, [(y.min()-.5, y.max()+.5)])) - radius
    if radial < .5:
        raise ValueError(f"mic fouls shutoff, margin {radial:.3f} mm")
    print(f"mic lead {length:.1f} mm, turns ≥ {gap:.3f}, spring {pads[0]:.3f}/{pads[1]:.3f}, "
          f"shutoff slab radial gap {radial:.3f} mm")

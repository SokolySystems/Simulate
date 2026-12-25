"""172S cushions, restraints and seat hardware. Dimensions estimated from 0399–0400 and 0418–0419."""

import c172_upholstery as pattern
import numpy as np
from surfaces import X, Y, Z, circle, rounded, smooth_curve, triangles, unit

UP = unit(Z - .136 * Y)
AHEAD = np.cross(UP, X)
BACK = (-X, UP, AHEAD)


def leather(u, v, across, half, base):
    """Crowd the hide into the seam, gathering it where the stitching turns."""
    x = abs(u)
    inner, outer = .076, .323
    # A T in each place. Stop the vertical split at the thigh/shoulder join.
    centre = .200
    split = np.hypot(x - centre, np.maximum(v - across, 0))
    join = np.hypot(v - across, np.maximum(np.maximum(inner - x, x - outer), 0))
    seams = np.minimum.reduce([abs(x - inner), abs(x - outer), split, join])
    saddle = np.exp(-((x - centre) / .122)**4)
    bulge = .018 * (1 - saddle) + .010 * (1 - np.exp(-seams / .048))
    gather = 0.
    for corner in (inner, centre, outer):
        du, dv = x - corner, v - across
        gather += .0018 * np.cos(495 * (du + .45 * dv)) * np.exp(-(du**2 + dv**2) / .00039)
    # The centre roll bends round the two hips. Move the sample grid
    # with the fold so the closest stations still straddle its bottom.
    bow = np.sin(np.pi * v / (2 * half[1]))
    warp = np.sign(u) * np.exp(-((x - inner) / .10)**2) * np.minimum(x / inner, 1)
    u = u + (.020 * bow if base else -.014 * bow) * warp
    v = v + .009 * saddle * np.cos(np.pi * v / (2 * half[1]))
    return u, v, bulge + gather - .009 * np.exp(-(seams / .0055)**1.45)


def cushion(mesh, centre, width, length, depth, back=False, fleece=False):
    """Closed cushion with a rolled edge. The covering follows the crown into each fold."""
    a, b, n = BACK if back else (X, Y, Z)
    half = np.array([width, length]) * .5
    radius = .071
    across = -.040 if back else .021
    marks = [[], []] if fleece else [[-.323, -.200, -.076, .076, .200, .323], [across]]
    grid = [pattern.stations(h, radius, seams) for h, seams in zip(half, marks)]
    xy = np.stack(np.meshgrid(*grid, indexing="ij"), axis=-1)
    face = pattern.round_corners(xy, half, radius)
    u, v = np.moveaxis(face, -1, 0)
    rim = np.maximum(0, pattern.rim_distance(face, half, radius))
    if fleece:
        # Large irregular tufts break the silhouette. Finer curls use the fleece relief.
        pad = .016 + .012 * (u / half[0])**2 - .011 * (v / half[1])**2
        pad += .0025 * np.sin(117 * u + 55 * v) * np.cos(89 * v - 61 * u)
        pad += .0019 * np.cos(151 * v + 93 * u)
        # Vary the cover edge as well as its pile. Sides otherwise read
        # as perfectly smooth foam at a grazing angle.
        u = u * (1 + .010 * np.sin(97 * v) + .005 * np.sin(155 * v))
        v = v * (1 + .006 * np.cos(91 * u))
    else:
        u, v, pad = leather(u, v, across, half, not back)
    edge = np.clip(1 - rim / .054, 0, 1)
    height = depth / 2 - .051 * (1 - np.sqrt(1 - edge**2))
    height += np.minimum(1, rim / .031) * pad
    grid = centre + u[..., None] * a + v[..., None] * b + height[..., None] * n
    ids = np.arange(u.size).reshape(u.shape)
    faces = [triangles(ids[:-1, :-1], ids[1:, :-1], ids[1:, 1:], ids[:-1, 1:])]
    ring = np.r_[ids[:-1, 0], ids[-1, :-1], ids[:0:-1, -1], ids[0, :0:-1]]
    points = [grid.reshape(-1, 3)]
    outline = points[0][ring] - centre - (depth / 2 - .051) * n
    for scale, level in [(1.006, -.010), (1., .018 - depth / 2), (.974, -.5 * depth)]:
        lower = np.arange(len(ring)) + sum(map(len, points))
        points.append(centre + scale * outline + level * n)
        faces.append(triangles(lower, np.roll(lower, -1), np.roll(ring, -1), ring))
        ring = lower
    mesh.add(np.vstack(points), np.vstack(faces))
    mesh.cap(points[-1][::-1])


def headrest(part, back, height):
    """An oval drum with slightly flattened underside and piped end panels."""
    for dx in (-.064, .064):
        base = back + dx * X + (.5 * height - .035) * UP
        part("Chrome").bar(base, base + .094 * UP, .006, 14)
        part("Charcoal").bar(base + .027 * UP, base + .039 * UP, .011, 16)
    head = back + (.5 * height + .078) * UP
    c, s = circle(36)
    section = np.outer(.070 * c + .008 * s, AHEAD) + np.outer(.070 * s + .007 * c**2, UP)
    profile = [(.132, .27), (.130, .64), (.125, .87), (.121, .92), (.104, .982), (.058, 1.)]
    part("Leather", "Headrests").loft([
        head + side * d * X + scale * section for side in (-1, 1)
        for d, scale in profile[::-side]
    ])
    for side in (-1, 1):
        path = head + side * .122 * X + .92 * section
        part("Piping").sweep(path, .0019, X, 8, closed=True)


def belt(part, path, finish="Strap", guide=X, width=.038):
    """Webbing with narrow selvages integral to the rolled section."""
    curve = smooth_curve(path, 36, samples_per_seg=24)
    part(finish).sweep(curve, 1., guide, section=rounded(width, .0036, .0014, 2))


def restraints(part, side, front):
    if front:
        # Both upper webs emerge from the same cream cover on the overhead spine.
        belt(part, [(side * x, y, z) for x, y, z in (
            (.019, -.238, .659), (.029, -.242, .531), (.051, -.253, .373),
            (.057, -.222, .325), (.063, -.170, .283), (.085, -.151, .188),
            (.102, -.110, -.062), (.078, -.078, -.172), (.047, -.035, -.199))])
        guide = np.array([side * .058, -.247, .363])
        u, v = rounded(.056, .039, .012, 4).T
        part("WindowTaupe").sweep(guide + np.outer(u, X) + np.outer(v, Y),
                                  .0045, Z, 8, closed=True)
        part("WindowTaupe").bar(guide - .016 * Y, guide - .061 * Y - .030 * Z, .005)
        latch = np.array([side * .044, -.029, -.214])
        part("Webbing").box(latch - .066 * Z, (.026, .034, .121), .005, 3)
        part("AnodizedBlack").box(latch, (.034, .043, .055), .006, 4, bevel=.003)
        part("Red").box(latch + .027 * Z, (.024, .027, .007), .002, 3, bevel=.001)
        part("Brushed").box(latch + .035 * Z, (.017, .005, .016), .002, 3)
    else:
        belt(part, [(side * x, y, z) for x, y, z in (
            (.371, -1.177, .201), (.384, -1.133, .211), (.356, -1.056, .182),
            (.332, -1.005, .093), (.333, -.988, -.055), (.352, -.967, -.222))])
        part("AnodizedBlack").box((side * .334, -.981, -.035), (.041, .010, .035), .003)
        belt(part, [(side * x, y, z) for x, y, z in (
            (.015, -1.043, -.246), (.052, -.997, -.210), (.126, -.957, -.224),
            (.222, -.945, -.232), (.304, -.962, -.228), (.355, -.983, -.213))],
             "Webbing", Y, .044)
        latch = np.array([side * .300, -.960, -.211])
        part("Yoke").box(latch, (.043, .047, .035), .006, 4, bevel=.004)
        part("Brushed").box(latch - .022 * side * X, (.006, .036, .009), .002)


def support(part, x):
    """Slotted tracks, sliding feet and seat adjustment handle (0418)."""
    for dx in (-.129, .129):
        p = np.array([x + dx, -.029, -.473])
        part("Alloy", "Rails").box(p, (.025, .692, .010), .002, 3, bevel=.001)
        for sign in (-1, 1):
            part("Brushed").box(p + .007 * sign * X + .008 * Z, (.008, .688, .008), .002, 3)
        for y in np.linspace(-.32, .32, 27):
            c = p + y * Y + .005 * Z
            part("Retainer").bar(c, c + .0006 * Z, .0028, 8)
        for y in (-.135, .158):
            c = p + y * Y
            part("Scuffed").box(c + .019 * Z, (.028, .066, .018), .004, 3, bevel=.002)
            part("Scuffed").bar(c + .024 * Z, c + .101 * Z + .020 * Y, .012, 10)
    p = np.array([x, .123, -.419])
    part("BluedSteel").bar(p - .138 * X, p + .138 * X, .004)
    part("BluedSteel").bar(p, p + .113 * Y - .020 * Z, .005)
    part("Yoke").bar(p + .099 * Y - .018 * Z, p + .144 * Y - .026 * Z, .010)
    part("Scuffed").box((x, .004, -.394), (.346, .401, .029), .010, 4, bevel=.005)


def seat_pair(assembly, front):
    part = assembly.group("Cabin/" + ("FrontSeats" if front else "RearBench"))
    y = .004 if front else -.870
    height = .648 if front else .532
    if not front:
        cushion(part("Leather"), np.array([0, y, -.324]), .830, .479, .141)
        cushion(part("Leather"), np.array([0, y - .238, -.034]), .825, height, .139, back=True)
        part("WindowTaupe").box((0, y, -.425), (.752, .415, .104), .021, 4, bevel=.009)
    for side in (-1, 1):
        x = side * (.225 if front else .201)
        back = np.array([x, y - .238, .029 if front else -.034])
        if front:
            support(part, x)
            cushion(part("Sheepskin"), back, .412, height, .153, back=True, fleece=True)
            cushion(part("Sheepskin"), np.array([x, y, -.316]), .413, .488, .155, fleece=True)
        headrest(part, back, height)
        restraints(part, side, front)

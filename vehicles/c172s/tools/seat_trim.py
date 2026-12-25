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
    inner, outer = .072, .284
    # A T in each place. Stop the vertical split at the thigh/shoulder join.
    centre = .178
    split = np.hypot(x - centre, np.maximum(v - across, 0))
    join = np.hypot(v - across, np.maximum(np.maximum(inner - x, x - outer), 0))
    seams = np.minimum.reduce([abs(x - inner), abs(x - outer), split, join])
    saddle = np.exp(-((x - centre) / .110)**4)
    bulge = .042 * (1 - saddle) + .020 * (1 - np.exp(-seams / .034))
    bulge += .021 * saddle * np.tanh((v - across) / .060)
    bulge -= .015 * saddle * np.exp(-((v + .115) / .090)**2)
    if not base:
        bulge += .019 * np.exp(-((v - .124) / .115)**2)
        # The centre roll stands proud at the base but falls back under
        # the headrests. Straighten the join across each shoulder panel.
        bulge += .014 * np.exp(-(x / .056)**2)
        bulge -= .032 * np.exp(-(x / .140)**4) * np.clip((v - .045) / .160, 0, 1)
        bulge += .016 * saddle * np.exp(-((v - across) / .045)**2)
        bulge += .008 * saddle * np.exp(-((v + .192) / .047)**2)
    gather = 0.
    for corner in (inner, centre, outer):
        du, dv = x - corner, v - across
        gather += .0026 * np.cos(298 * (du + .42 * dv)) * np.exp(-(du**2 + dv**2) / .00125)
    # The centre roll bends round the two hips. Move the sample grid
    # with the fold so the closest stations still straddle its bottom.
    bow = np.sin(np.pi * v / (2 * half[1]))
    warp = np.sign(u) * np.exp(-((x - inner) / .10)**2) * np.minimum(x / inner, 1)
    u = u + (-.020 if base else -.006 + .011 * bow) * warp
    if not base:
        # The side roll turns in beside the quarter light. Keep the transverse
        # join straight across the two lower panels.
        u -= np.sign(u) * .052 * np.clip((x - .28) / .133, 0., 1.)**1.4
    else:
        v += .018 * saddle * np.cos(np.pi * v / (2 * half[1]))
        # The pan drops towards the lap belt and sweeps forward round each thigh.
        bulge += .14 * (v - across) - .013
        v += .009 * warp * np.sign(u) + (.085 - .010 * saddle) * np.exp(-((v - half[1]) / .079)**2)
        bulge += .13 * np.minimum(v - across, 0.)
        # Ease the centre of the hollow up to meet the rear apron under the buckle.
        bulge += .037 * saddle * np.exp(-((v + .127) / .078)**2)
    return u, v, bulge + gather - .006 * np.exp(-(seams / .004)**1.45)


def cushion(mesh, centre, width, length, depth, back=False, fleece=False, binding=None, fringe=None):
    """Closed cushion with a rolled edge. The covering follows the crown into each fold."""
    a, b, n = BACK if back else (X, Y, Z)
    half = np.array([width, length]) * .5
    radius = .071
    across = -.069 if back else .067
    marks = [[], []] if fleece else [[-.284, -.178, -.072, .072, .178, .284], [across]]
    grid = [pattern.stations(h, radius, seams) for h, seams in zip(half, marks)]
    if fleece:
        # Keep the extra subdivisions on the silhouette and the turned edges.
        grid = [np.r_[axis[axis < radius - h], np.linspace(radius - h, h - radius,
                       round((2 * h - 2 * radius) / .016)), axis[axis > h - radius]]
                for axis, h in zip(grid, half)]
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
        side = np.clip((half[1] - abs(v) - radius) / .045, 0, 1)
        end = np.clip((half[0] - abs(u) - radius) / .045, 0, 1)
        u = u * (1 + side * (.010 * np.sin(97 * v) + .005 * np.sin(155 * v)))
        v = v * (1 + end * .006 * np.cos(91 * u))
        u += side * .0015 * np.sin(274 * v + np.sin(124 * v)) * np.abs(u / half[0])**5
        v += end * .0013 * np.sin(249 * u + np.cos(113 * u)) * np.abs(v / half[1])**5
    else:
        u, v, pad = leather(u, v, across, half, not back)
    edge = np.clip(1 - rim / .054, 0, 1)
    height = depth / 2 - .051 * (1 - np.sqrt(1 - edge**2))
    height += np.minimum(1, rim / .031) * pad
    if fleece and not back:
        # The cover rounds off above the gap over the bottle and hangs
        # further down at mid-span than over either frame tube.
        u *= 1 - .027 * (u / half[0])**4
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
    if fleece and not back:
        # The apron drops over the front frame and rounds under the cushion.
        for layer in points[-2:]:
            across_seat = (layer[:, 0] - centre[0]) / half[0]
            front = np.clip((layer[:, 1] - centre[1]) / half[1], 0., 1.)
            layer[:, 2] -= front * (.014 - .022 * across_seat**2)
            layer[:, 2] += .0016 * np.sin(383 * layer[:, 0])
    if binding is not None:
        # The cover wraps around the whole back, with a thicker shoulder
        # and a progressively thinner skirt above the seat pan.
        def wrap(vertices):
            t = (vertices - centre) @ b
            shift = np.interp(t, [-.290, -.090, .030, .085, .115, .160, .195, .225, .270, .29],
                              [.052, .031, .008, -.008, -.024, -.052, -.065, -.066, -.056, -.048])
            # The outboard half is pulled tight over the shoulder and the
            # side below it runs close to the aft door post (0399). The
            # loose inboard seam is visible end-on in 0400.
            outside = np.clip(np.sign(centre[0]) * (vertices[:, 0] - centre[0]) / half[0], 0, 1)
            shift += outside**2 * np.interp(t, [-.27, -.15, .04, .10, .17, .24, .28],
                                            [-.018, -.052, -.058, -.033, .003, .044, .050])
            # At the inboard edge the skirt falls aft of the shoulder.
            # 0400 measures the dark fold past the rounded top of the cover.
            inside = np.clip(-np.sign(centre[0]) * (vertices[:, 0] - centre[0]) / half[0], 0, 1)
            shift -= inside**2 * np.interp(t, [-.29, -.15, .03, .08, .15, .18, .22, .29],
                                           [0., .004, .0125, .0115, .0005, .003, -.001, .001])
            return vertices + np.outer(shift, Y)

        points = [wrap(layer) for layer in points]
        bound_edge(binding, points[-2], n)
    if fringe is not None:
        pile_tips(fringe, points[-2] if back else points[-1], n, back)
    mesh.add(np.vstack(points), np.vstack(faces))
    mesh.cap(points[-1][::-1])


def pile_tips(mesh, ring, n, back):
    """Taper a few fibres from each lock as it curls under the edge."""
    rng = np.random.default_rng(399 if back else 418)
    edges = np.roll(ring, -1, axis=0) - ring
    lengths = np.linalg.norm(edges, axis=1)
    stations = np.r_[0., np.cumsum(lengths)]
    steps = np.arange(0., stations[-1], .00073)
    ids = np.searchsorted(stations[1:], steps, side="right")
    tangent = edges[ids] / lengths[ids, None]
    outward = np.cross(tangent, n)
    roots = ring[ids] + (steps - stations[ids])[:, None] * tangent
    count = len(steps)
    loft = rng.uniform(.004, .012, (count, 1))
    for _ in range(7):
        lean = rng.normal(.0006, .0031, (count, 1))
        root = roots + rng.uniform(-.001, .001, (count, 1)) * tangent
        # The rolled edge of the back meets its dark binding. Only a
        # short fringe rises from that join, not across the broad side.
        root += n * (rng.uniform(-.004, .012, (count, 1)) if back else .003)
        root -= outward * .001
        wide = rng.uniform(.000063, .00017, (count, 1)) * tangent
        d = loft * (.65 * outward - .72 * n) + lean * tangent
        if back:
            d *= .64
        tip = root + d + rng.uniform(-.002, .002, (count, 3))
        # A closed triangular lock tapers to a single tip. Keep the three
        # long facets separate so that their normals stay on the lit side.
        crest = root + .00012 * unit(np.cross(tip - root, tangent))
        lock = np.stack([root - wide, root + wide, crest, tip], axis=1)
        faces = [[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]]
        points = lock[:, faces].reshape(-1, 3)
        mesh.add(points, np.arange(len(points)).reshape(-1, 3))


def bound_edge(mesh, ring, normal):
    """Fold the dark binding over the back of the sheepskin, including its short nap."""
    d = np.linalg.norm(np.roll(ring, -1, axis=0) - ring, axis=1)
    station = np.r_[0., np.cumsum(d)]
    arc = np.linspace(0, station[-1], round(station[-1] / .0045), endpoint=False)
    path = np.stack([np.interp(arc, station, np.r_[col, col[0]]) for col in ring.T], axis=1)
    tangent = unit(np.roll(path, -1, axis=0) - np.roll(path, 1, axis=0))
    outward = unit(np.cross(tangent, normal))
    rng = np.random.default_rng(400)
    # Alternate tufts and narrow recesses without changing the underlying foam.
    pile = rng.uniform(.0005, .0031, len(arc))
    loops = []
    for depth, distance in ((-.014, -.005), (-.015, .001), (-.016, .0035),
                            (-.018, .004), (-.019, .002), (-.020, -.009)):
        bulge = distance + (pile if distance > .003 else 0.)
        loops.append(path + outward * np.asarray(bulge).reshape(-1, 1) + depth * normal)
    mesh.loft(np.stack(loops, axis=1), closed=True)


def headrest(part, back, height):
    """An oval drum with slightly flattened underside and piped end panels."""
    for dx in (-.064, .064):
        base = back + dx * X + (.5 * height - .035) * UP
        part("Chrome").bar(base, base + .086 * UP, .006, 14)
        part("Charcoal").bar(base + .024 * UP, base + .033 * UP, .011, 16)
    head = back + (.5 * height + .063) * UP
    c, s = circle(48)
    # Squeeze the lower rear quarter against the posts. Small radial gathers
    # die out a few centimetres inboard of the welt.
    flat = np.maximum(s, -.84 + .10 * c)
    section = np.outer(.061 * c - .008 * s, AHEAD) + np.outer(.069 * flat, UP)
    angle = np.arctan2(s, c)
    gather = ((.017 * np.cos(13 * angle + 3 * c) + .012 * np.sin(17 * angle))
              * (.68 - .58 * s))[:, None]
    profile = [(.127, .33), (.126, .71), (.124, .89), (.120, .95),
               (.115, .98), (.106, 1.), (.073, 1.035), (.039, 1.046)]

    def ring(side, d, scale):
        return head + side * d * X + (scale + gather * np.exp(-((d - .116) / .026)**2)) * section

    part("Leather", "Headrests").loft([
        ring(side, d, scale) for side in (-1, 1) for d, scale in profile[::-side]
    ])
    for side in (-1, 1):
        part("Piping").sweep(ring(side, .121, .95), .0017, X, 7, closed=True)


def belt(part, path, finish="Strap", guide=X, width=.038):
    """Webbing with narrow selvages integral to the rolled section."""
    curve = smooth_curve(path, 26, samples_per_seg=24)
    part(finish).sweep(curve, 1., guide, section=rounded(width, .0036, .0014, 2))
    if finish == "Strap":
        # Light warp bands on the shoulder harness, visible on both sides in 0399.
        for offset in (-.008, .008):
            stripe = rounded(.007, .0042, .0005, 2) + [offset, 0]
            part("StrapWarp").sweep(curve, 1., guide, section=stripe)


def restraints(part, side, front, station):
    if front:
        # Both upper webs emerge from the same cream cover on the overhead spine.
        belt(part, [(side * .032, -.502, .591), (side * .037, -.495, .537)] +
             [(side * x, y + station, z) for x, y, z in (
            (.055, -.342, .293),
            (.057, -.264, .276), (.057, -.252, .249), (.060, -.230, .169),
            (.062, -.193, .060), (.068, -.127, -.062), (.078, -.078, -.172), (.047, -.035, -.199))])
        guide = np.array([side * .058, station - .342, .292])
        u, v = rounded(.064, .048, .017, 4).T
        part("WindowTaupe").sweep(guide + np.outer(u, X - .30 * side * Z) + np.outer(v, Y),
                                  .008, Z, 10, closed=True)
        part("WindowTaupe").bar(guide - .021 * Y, guide - .061 * Y - .031 * Z, .006)
        latch = np.array([side * .044, station - .029, -.214])
        part("Webbing").box(latch - .066 * Z, (.026, .034, .121), .005, 3)
        part("AnodizedBlack").box(latch, (.034, .043, .055), .006, 4, bevel=.003)
        part("Red").box(latch + .027 * Z, (.024, .027, .007), .002, 3, bevel=.001)
        part("Brushed").box(latch + .035 * Z, (.017, .005, .016), .002, 3)
    else:
        belt(part, [(side * x, y, z) for x, y, z in (
            (.338, -1.137, .191), (.312, -1.053, .209), (.281, -.989, .196),
            (.265, -.936, .151), (.261, -.934, .094), (.249, -.937, .036),
            (.247, -.935, -.042), (.253, -.934, -.066), (.286, -.925, -.121),
            (.318, -.904, -.182), (.338, -.883, -.243))])
        # Stitched return above the tongue. Leave the latching slot open.
        trim = part("AnodizedBlack")
        tongue = np.array([side * .237, -.929, -.065])
        trim.box(tongue + .012 * side * X, (.023, .010, .036), .002)
        trim.box(tongue - .015 * side * X, (.006, .009, .034), .002)
        for sign in (-1, 1):
            trim.box(tongue - .007 * side * X + sign * .014 * Z, (.017, .009, .007), .002)
            part("Piping").bar((side * .230, -.934, sign * .004 + .031),
                               (side * .268, -.934, sign * .004 + .031), .0008, 6)
        belt(part, [(side * x, y, z) for x, y, z in (
            (.000, -.856, -.232), (.040, -.862, -.238), (.081, -.864, -.247),
            (.123, -.865, -.254), (.163, -.885, -.271), (.178, -.892, -.275))],
             "Webbing", Y, .044)
        latch = np.array([side * .164, -.885, -.271])
        part("Yoke").box(latch, (.043, .047, .035), .006, 4, bevel=.004)
        part("Brushed").box(latch - .022 * side * X, (.006, .036, .009), .002)


def support(part, x, station):
    """Slotted tracks, sliding feet and seat adjustment handle (0418)."""
    side = np.sign(x)
    front = station + .220
    for dx in (.119, .397):
        p = np.array([side * dx, -.040, -.577])
        part("Alloy", "Rails").box(p, (.025, .754, .010), .002, 3, bevel=.001)
        for sign in (-1, 1):
            part("Brushed").box(p + .007 * sign * X + .008 * Z, (.008, .750, .008), .002, 3)
        part("Scuffed").box(p + .005 * Z, (.007, .747, .001))
        for y in np.linspace(-.345, .345, 27):
            c = p + y * Y + .005 * Z
            part("Retainer", "TrackHoles").bar(c, c + .0006 * Z, .0028, 8)
        for y in (station - .110, front):
            c = np.array([side * dx, y, -.556])
            part("Scuffed").box(c, (.028, .054, .018), .004, 3, bevel=.002)
            # Broad flat sides visible where the frame meets the track in 0419.
            part("BluedSteel").sweep([c, c + .146 * Z - .048 * Y], 1., X,
                                     section=rounded(.025, .033, .004, 2))
            part("Brushed").bar(c - .015 * X, c + .015 * X, .0035, 8)
    # The cross rod sits just above the rollers. Follow its bent release wire
    # up to the middle of the spool-shaped grip in 0418.
    rod = np.array([side * .255, front, -.545])
    part("Alloy").bar(rod - .139 * X, rod + .139 * X, .004)
    for sign in (-1, 1):
        part("Retainer").bar(rod + sign * .128 * X, rod + sign * .061 * X, .006)
    handle = np.array([side * .273, front - .002, -.488])
    part("Brushed").bar(handle, handle - .022 * Y + .084 * Z, .006, 8)
    part("BlackGloss").revolve(handle, X, [(-.041, .014), (-.038, .015),
        (-.027, .010), (-.020, .009), (.020, .009), (.027, .010), (.038, .015), (.041, .014)])
    part("Alloy").bar(handle - .005 * X, handle + .005 * X, .0105)
    for offset in (.061, -.044):
        part("BluedSteel").bar(rod + side * offset * X, handle + .14 * offset * X, .0025, 8)
    if side < 0:
        # Inboard crank on the pilot side only. The other foot has a cable loop.
        pivot = np.array([-.136, front - .022, -.520])
        arm = smooth_curve([pivot, pivot + .074 * Y + .012 * X, pivot + .098 * Y + .010 * X,
                            pivot + .168 * Y - .041 * X, pivot + .195 * Y - .040 * X], 24)
        part("BlackGloss").sweep(arm, 1., Z, section=rounded(.018, .014, .005, 2))
        part("BluedSteel").bar(pivot - .012 * X, pivot + .026 * X, .011)
        part("Retainer").bar(arm[-1] - .021 * Y, arm[-1], .012)
        part("Alloy").bar(arm[-1], arm[-1] + .001 * Y, .008)
    else:
        cable = smooth_curve([rod - .14 * X, rod - .075 * X, rod - .017 * Y,
                              rod - .059 * X - .045 * Y + .012 * Z,
                              rod - .13 * X - .076 * Y + .128 * Z], 24)
        part("Yoke").sweep(cable, .0022, Z, 6)
    part("Scuffed").box((x, station, -.394), (.363, .401, .029), .010, 4, bevel=.005)


def seat_pair(assembly, front):
    part = assembly.group("Cabin/" + ("FrontSeats" if front else "RearBench"))
    y = -.787
    height = .555 if front else .505
    if not front:
        cushion(part("Leather"), np.array([0, y, -.324]), .830, .374, .141)
        cushion(part("Leather"), np.array([0, -1.054, -.036]), .825, height, .139, back=True)
        # Soft rear apron visible between the two split pads.
        part("Leather").box((0, -.992, -.311), (.800, .148, .102), .032, 4, bevel=.014)
        part("WindowTaupe").box((0, y, -.477), (.752, .359, .208), .021, 4, bevel=.009)
    for side in (-1, 1):
        if front:
            # Seats independently slid aft on the two pairs of tracks in 0399.
            y = -.186 if side < 0 else -.161
        x = side * (.225 if front else .178)
        back = np.array([x, y - .304, .001] if front else [x, -1.054, -.036])
        if front:
            support(part, x, y)
            cushion(part("Sheepskin"), back, .419, height, .122, back=True, fleece=True,
                    binding=part("FurBinding"), fringe=part("Sheepskin", "BackNap"))
            cushion(part("SeatPile"), np.array([x, y, -.330]), .439, .501, .186,
                    fleece=True, fringe=part("SeatPile", "ApronNap"))
        headrest(part, back - (.068 if front else 0.) * Y, height)
        restraints(part, side, front, y)

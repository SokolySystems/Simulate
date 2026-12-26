"""172S cushions, restraints and seat hardware. Dimensions estimated from 0399–0400 and 0418–0419."""

import c172_upholstery as pattern
import numpy as np
from cabin_stations import FLOOR_FRAME, TRACK_Y, CEILING, FLOOR
from surfaces import X, Y, Z, circle, rounded, smooth_curve, triangles, unit

UP = unit(Z - .136 * Y)
AHEAD = np.cross(UP, X)
BACK = (-X, UP, AHEAD)


# Half-widths of the insert seams in 0400, measured from the centreline.
BACK_SEAMS = (.069, .184, .273)
BASE_SEAMS = (.085, .182, .284)


def leather(u, v, across, half, base):
    """Cut the two T-shaped inserts and centre bolster on the same seam grid."""
    x = abs(u)
    inner, split, outer = BASE_SEAMS if base else BACK_SEAMS
    # The pleats stop at the broad shoulder/thigh strip. Smooth crowns
    # across the strip keep the parting line straight under the headrests.
    band = np.maximum(inner - x, x - outer)
    shoulder = np.hypot(v - across, np.maximum(band, 0))
    pleat = np.hypot(x - split, np.maximum(v - across, 0))
    seam = np.minimum.reduce([abs(x-inner), abs(x-outer), pleat, shoulder])
    crown = np.exp(-(x/(inner+.005))**4)
    ends = 1 - np.exp(-(x/.298)**8)
    broad = .5 + .5*np.tanh((v-across)/.027)
    gather = np.sin(365*(x-.31*v)) * np.exp(-(seam/.021)**2 - ((v-across)/.036)**2)
    depth = .0053*np.exp(-(seam/.0035)**2) + .009*np.exp(-seam/.018)
    # Narrow weld around each panel with the same radius at both ends.
    if base:
        pad = .003 + .045*crown + .019*ends + .029*broad + .062*v - .11*across
        pad -= .012*np.exp(-((v+.055)/.095)**2)
        # The front rolls turn around the tangent of the thigh support.
        length = .078*np.exp(-((v-half[1])/.084)**2)
        v = v + length + .011*(1-crown)*np.cos(np.pi*v/(2*half[1]))
        u = u*(1+.05*np.exp(-(x/.26)**4))
    else:
        pad = .004 + .054*crown + .019*ends + .027*broad - .036*v
        pad += .018*np.exp(-((v+.130)/.096)**2) + .016*np.exp(-((x-.276)/.085)**2)
        pad -= .026*np.exp(-((v-.218)/.070)**2)
        pad -= .023*crown*np.clip((v-.08)/.15, 0, 1)
        # Keep the bolster gently tapered. Seat-back roll under the
        # webbing at the outer edge and at the lap strap below.
        u = u*(1+.14*np.exp(-(x/.135)**2)*(1-v/half[1]))
        # The transverse weld rolls down towards each outboard bolster.
        v = v-.021*crown*np.clip(-v/half[1], 0, 1)**2
        v = v+(.014-.031*(x/outer)**2)*np.exp(-((v-across)/.103)**2)
    # Both inserts run about 10 mm to port in 0400. The back pattern
    # is cut looking aft. Ease the seam back into the fixed outer piping.
    u = u + (-.010 if base else .010)*np.exp(-(x/.22)**4)
    return u, v, pad + .0012*gather - depth


def cushion(mesh, centre, width, length, depth, back=False, fleece=False, binding=None, fringe=None):
    """Closed cushion with a rolled edge. The covering follows the crown into each fold."""
    a, b, n = BACK if back else (X, Y, Z)
    half = np.array([width, length]) * .5
    radius = .071
    across = -.084 if back else .079
    seams = BACK_SEAMS if back else BASE_SEAMS
    marks = [[], []] if fleece else [np.r_[-np.array(seams)[::-1], seams], [across]]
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
        u, v, pad = leather(u, v.copy(), across, half, not back)
    edge = np.clip(1 - rim / .054, 0, 1)
    height = depth / 2 - .051 * (1 - np.sqrt(1 - edge**2))
    height += np.minimum(1, rim / .031) * pad
    if fleece and not back:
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
            round_apron(layer, centre)
        # Carry some of the flare up to the preceding ring.
        points[-2][:, :2] = .52 * points[-2][:, :2] + .48 * points[-1][:, :2]
        points[-2][:, 2] = np.maximum(points[-2][:, 2], points[-1][:, 2] + .009)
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


def round_apron(layer, centre):
    """Two independent hems measured across the seat in 0418 and 0419."""
    x, y, z = layer.T
    u = (abs(x) - .225) / .215
    front = np.clip((y - centre[1]) / .250, 0., 1.)
    # Millimetres at the inner return, through the front to the outer corner.
    if centre[0] < 0:
        hem = [6.6, 2.1, 3.4, 31.6, 24.6, 18.6, 10.1]
        inside, outside, advance, back, turn = 14.8, 12.5, 12.5, 20., 14.5
    else:
        hem = [14.8, -.3, 2.9, 10.7, 36.2, .2, 0.]
        inside, outside, advance, back, turn = 0., 3.7, -3.1, -3.7, -17.7
    rise = np.interp(u, [-1., -.86, -.62, -.32, .2, .65, 1.], hem)
    inner = np.maximum(-u, 0.)
    x += .001 * np.sign(x) * (outside * np.maximum(u, 0.)**2 - inside * inner**2)
    turn_in = front * inner**3
    x += .0226 * turn_in
    y += .001 * advance * front + (.0321 if centre[0] < 0 else -.0241) * turn_in
    z += .001 * (front * rise + (1 - front) * (back + turn * inner**3))
    if centre[0] < 0:
        # Pull the leading fold over the inboard bracket. The centre of
        # the fold falls below the lip on either side in 0418 and 0419.
        leading = np.clip((y + .010) / .080, 0., 1.)
        fold = leading * np.exp(-((x + .060) / .036)**2)
        z += leading * np.interp(-x, [0, .028, .058, .092, .131, .191],
                                  [.0012, .0076, .0083, .0097, .0127, 0]) - .00684 * fold
        y += .0151 * leading * np.exp(-((x + .065) / .066)**2) - .0095 * fold
        x += .00538 * leading * np.exp(-((x + .063) / .049)**2)
        x -= .00283 * np.exp(-((y - .0814) / .0305)**2 - (x / .035)**2)


def pile_tips(mesh, ring, n, back):
    """Taper a few fibres from each lock as it curls under the edge."""
    rng = np.random.default_rng(399 if back else 418)
    edges = np.roll(ring, -1, axis=0) - ring
    lengths = np.linalg.norm(edges, axis=1)
    stations = np.r_[0., np.cumsum(lengths)]
    steps = np.arange(0., stations[-1], .00062)
    ids = np.searchsorted(stations[1:], steps, side="right")
    tangent = edges[ids] / lengths[ids, None]
    outward = np.cross(tangent, n)
    roots = ring[ids] + (steps - stations[ids])[:, None] * tangent
    # Only the exposed hem needs geometry. Omit the skirt under the
    # seat back, the bottom of the backrest and the concealed returns.
    visible = roots[:, 2] > -.225 if back else roots[:, 1] > -.195
    roots, tangent, outward = (a[visible] for a in (roots, tangent, outward))
    count = len(roots)
    for _ in range(2):
        size = (count, 1)
        root = roots + rng.uniform(-.0008, .0008, size) * tangent
        root += n * rng.uniform(-.002, .005 if not back else .012, size)
        root -= outward * rng.uniform(.0003, .0022, size)
        direction = unit(outward * rng.uniform(.25, 1., size) - n * rng.uniform(.3, 1., size)
                         + tangent * rng.normal(0., .91, size))
        length = .003 + .006 * rng.random(size)**2
        curl = unit(np.cross(direction, tangent))
        tip = root + direction * length
        knee = root + .40 * (tip - root) + curl * length * rng.uniform(-.29, .29, size)
        # A single triangular section at the bend. The shader supplies
        # the hairs in the middle of the pad.
        width = rng.uniform(.00011, .00027, size)
        wide = np.cross(curl, direction) * width
        bend = curl * width
        lock = np.stack([root, knee - wide, knee + wide, knee + bend, tip], axis=1)
        faces = np.array([[0, 2, 1], [0, 3, 2], [0, 1, 3], [4, 1, 2], [4, 2, 3], [4, 3, 1]])
        mesh.add(lock, (faces + 5 * np.arange(count)[:, None, None]).reshape(-1, 3))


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
    # A single crown is weak evidence for the track stop. Keep the
    # mounting centred on the rails and set the two headrest stems.
    front = back[1] > -.9
    extension = (-.012 if back[0] < 0 else -.021) if front else (-.003 if back[0] > 0 else -.016)
    for dx in (-.064, .064):
        base = back + dx * X + (.5 * height - .035) * UP
        part("Chrome").bar(base, base + (.097 + extension) * UP, .006, 14)
        part("Charcoal").bar(base + .030 * UP, base + .041 * UP, .011, 16)
    head = back + (.5 * height + .063 + extension) * UP
    c, s = circle(36)
    # Squeeze the lower rear quarter against the posts. Small radial gathers
    # die out a few centimetres inboard of the welt.
    flat = np.maximum(s, -.84 + .10 * c)
    section = np.outer(.061 * c - .008 * s, AHEAD) + np.outer(.069 * flat, UP)
    angle = np.arctan2(s, c)
    gather = ((.017 * np.cos(13 * angle + 3 * c) + .012 * np.sin(17 * angle))
              * (.68 - .58 * s))[:, None]
    if front:
        gather *= 0.
        # The welt in 0400 runs along a flattened rear panel, with
        # the forward arc slightly fuller at the shoulder.
        head += .0026 * np.sign(back[0]) * X + .004 * Y - .009 * Z
        face = .062 * c - .006 * s
        flat_back = -.049 + .001 * s
        section = np.outer(np.maximum(face, flat_back), AHEAD) + np.outer(.074 * flat, UP)
    profile = [(.128, .10), (.127, .33), (.126, .71), (.124, .89), (.120, .95),
               (.115, .98), (.106, 1.), (.073, 1.035), (.039, 1.046)]

    def ring(side, d, scale):
        along = side * d
        if front:
            # Domed ends fall away from the crown, especially noticeable
            # looking down the long axis in 0400.
            fall = (d/.128)**3
            drop = .010 if back[0] < 0 else .021
            return head + along * X + scale * section - drop*fall*Z - .009*fall*Y
        tilt = along * np.sign(back[0]) / .121
        centre = head + along * X + (.004 + .012 * tilt) * Y - .006 * tilt**2 * Z
        return centre + (scale + gather * np.exp(-((d - .116) / .026)**2)) * section * [1, 1, 1.255]

    part("PearlHide" if front else "Leather", "Headrests").loft([
        ring(side, d, scale) for side in (-1, 1) for d, scale in profile[::-side]
    ])
    for side in (-1, 1):
        part("Piping").sweep(ring(side, .121, .95), .0017, X, 7, closed=True)


def belt(part, path, finish="Strap", guide=X, width=.038):
    """Webbing with narrow selvages integral to the rolled section."""
    curve = smooth_curve(path, 26, samples_per_seg=24)
    part(finish).sweep(curve, 1., guide, section=rounded(width, .0036, .0014, 2))
    if finish == "Strap" and guide is X:
        # Light warp bands on the shoulder harness, visible on both sides in 0399.
        for offset in (-.008, .008):
            stripe = rounded(.007, .0042, .0005, 2) + [offset, 0]
            part("StrapWarp").sweep(curve, 1., guide, section=stripe)


def restraints(part, side, front, station):
    if front:
        # Both upper webs emerge from the same cream cover on the overhead spine.
        # 0399 shows the shoulder webs fastened across empty seats.
        # 0400 looks along the right guide and fixes the depth of the loop.
        port = side < 0
        guide = np.array([-.112, station-.338, .278] if port else [.044, station-.378, .219])
        latch = np.array([-.313, station-.123, -.219] if port else [.367, station-.132, -.201])
        # Thread the loop before turning over the shoulder. Keep the
        # upper mounting fixed when the pilot's seat runs on its tracks.
        start = np.array([-.0145+side*.035, -.432-TRACK_Y, .746-FLOOR_FRAME[2]])
        turn = guide-start
        run = [start, start+.32*turn, start+.72*turn, guide]
        if port:
            run += [(-.134,station-.283,.221), (-.165,station-.244,.165),
                    (-.210,station-.204,.087), (-.237,station-.183,.009),
                    (-.256,station-.158,-.084), (-.294,station-.135,-.153),
                    latch + .029*Z]
        else:
            run += [(.052,station-.339,.266), (.115,station-.309,.282),
                    (.157,station-.256,.220), (.193,station-.225,.168),
                    (.218,station-.203,.092), (.293,station-.172,-.032),
                    (.337,station-.142,-.120), latch + .022*Z]
        belt(part, run, width=.045)
        u, v = rounded(.083, .070, .027, 3).T
        hoop = guide + np.outer(u, X - .27 * side * Z) + np.outer(v, Y)
        if not port:
            # Rolled guide returns behind the inside shoulder of the seat.
            hoop += np.outer(u,-.68*Y-.35*Z) - .019*Y + np.outer(v,.45*Z)
        guide_trim = part("WindowTaupe")
        guide_trim.sweep(hoop, .008, Z, 8, closed=True)
        foot = guide + side*(.068 if port else .106)*X - .073*Y - .016*Z
        for sign in (-1, 1):
            guide_trim.bar(guide + sign*.032*Y - (0. if port else .013)*Y, foot, .005, 8)
        part("Brushed").bar(foot,foot+side*.022*X,.005,8)
        belt(part, [(side*.045, station-.157, -.238), (side*.068, station-.128, -.210),
                    (side*.140, station-.124, -.204), latch], "Strap", Y, .044)
        belt(part, [latch, (side*.393, station-.107, -.200),
                    (side*.447, station-.110, -.221), (side*.447, station-.135, -.374),
                    (side*.427, station-.145, -.420)],
             "Webbing", Y, .044)
        part("AnodizedBlack").box(latch, (.041, .048, .065), .006, 4, bevel=.003)
        part("Red").box(latch + .032 * Z, (.031, .032, .008), .002, 3, bevel=.001)
        part("Brushed").box(latch + .035 * Z, (.021, .006, .021), .002, 3)
    else:
        # The two loose tongues rest at different distances from the bolster.
        offset = .096 if side < 0 else 0.
        belt(part, [(side * x, y, z) for x, y, z in (
            (.338, -1.155, .174), (.317 + offset*.30, -1.129, .229),
            (.289 + offset*.67, -1.054, .233), (.281 + offset*.77, -1.008, .220),
            (.264 + offset*.95, -.981, .190), (.265 + offset, -.958, .151),
            (.258 + offset, -.928, .094), (.247 + offset, -.916, .036),
            (.235 + offset, -.920, -.030), (.242 + offset, -.893, -.035),
            (.290 + .68 * offset, -.868, -.098), (.319 + .52 * offset, -.840, -.163),
            (.338 + .35 * offset, -.883, -.243))])
        # Stitched return above the tongue. Leave the latching slot open.
        trim = part("AnodizedBlack")
        tongue = np.array([side * (.240 + offset), -.889, -.034])
        trim.box(tongue + .012 * side * X, (.023, .010, .036), .002)
        trim.box(tongue - .015 * side * X, (.006, .009, .034), .002)
        for sign in (-1, 1):
            trim.box(tongue - .007 * side * X + sign * .014 * Z, (.017, .009, .007), .002)
            part("Piping").bar((side * (.238 + offset), -.932, sign * .004 + .031),
                               (side * (.276 + offset), -.932, sign * .004 + .031), .0008, 6)
        if side < 0:
            # Fit the front edge of the web independently of the
            # bolster. It crosses the seam of the thigh panel in 0400.
            web = [(0., -.8745, -.224), (-.041, -.868, -.226), (-.065, -.863, -.231),
                   (-.106, -.860, -.256), (-.145, -.863, -.270),
                   (-.183, -.862, -.268), (-.196, -.853, -.242)]
            size = (.052, .052, .040)
        else:
            web = [(0., -.8745, -.224), (.040, -.869, -.229), (.065, -.869, -.240),
                   (.100, -.871, -.262), (.125, -.874, -.268), (.159, -.868, -.230)]
            size = (.043, .047, .035)
        belt(part, web, "Webbing", Y, .044)
        latch = np.array(web[-1])
        part("Yoke").box(latch, size, .006, 4, bevel=.004)
        part("Brushed").box(latch - .5 * size[0] * side * X, (.006, .036, .009), .002)


def support(part, x, station):
    """Slotted tracks, sliding feet and seat adjustment handle (0418)."""
    side = np.sign(x)
    front = station + .220
    for dx in (.119, .397):
        # Hole centres at the top of the raised flanges, 0418 and 0419.
        if dx < .2:
            dx, rise = (.1171, .0010) if side < 0 else (.1240, .0015)
        else:
            dx, rise = .3977, .0128
        p = np.array([side * dx, -.040, -.577 + rise])
        part("Scuffed").box(p - .005 * Z, (.023, .753, .009), .002, 2)
        part("Runner", "Rails").box(p, (.033, .754, .010), .002, 3, bevel=.001)
        # A narrow inverted T. In 0418 the row of mounting holes is
        # visible along the foot next to the bottle, below the smooth
        # running edge. In 0419 the overhang masks most of that row.
        part("Alloy").box(p + .006 * Z, (.007, .747, .009), .001, 2)
        part("Runner").box(p + .010 * Z, (.011, .750, .005), .0015, 3)
        groove = p + .00522 * Z + side * .009 * X
        part("Scuffed", "TrackGroove").box(groove, (.0046, .748, .00055), .0002)
        for sign in (-1, 1):
            a = p + sign * .0057 * X + .0123 * Z
            part("Chrome", "RunningEdge").bar(a - .374 * Y, a + .374 * Y, .00087, 8)
            # Turn the carpet into the channel. A dark binding and
            # broken, polished streaks follow the direction of travel.
            b = p + sign * .0188 * X - .003 * Z
            part("Binding", "RailWelt").bar(b - .372 * Y, b + .372 * Y, .0034, 10)
        rng = np.random.default_rng(418 if dx < .2 else 419)
        for _ in range(28):
            u, v = rng.uniform([-.006, -.375], [.006, .295])
            a = p + .87 * u * X + v * Y + .01254 * Z
            finish = "Alloy" if u > 0 else "Brushed"
            part(finish, "WearLines" if u > 0 else "Polish").bar(
                a, a + rng.uniform(.009, .078) * Y, .00015, 5)
        if dx < .2 and side > 0:
            for y in np.linspace(-.345, .345, 27):
                c = p + y * Y + .005 * Z - side * .0104 * X
                part("Scuffed", "TrackHoles").bar(c, c + .00035 * Z, .00235, 12)
        for y in (station - .110, front):
            # Passenger roller centre sits 41 mm behind the pilot-side
            # offset on its mounting plate. Keep the carriage over the slot.
            passenger = side > 0 and dx < .2
            c = np.array([side * (dx + .002 if passenger else dx + .004),
                          y - (.041 if side > 0 else 0.), -.559 + rise])
            part("Scuffed").box(c, (.028, .054, .018), .004, 3, bevel=.002)
            # Broad flat sides visible where the frame meets the track in 0419.
            part("BluedSteel").sweep([c, c + .146 * Z - .048 * Y], 1., X,
                                     section=rounded(.025, .033, .004, 2))
            # Recessed roller and shouldered bolt between the two ears.
            # The bright outer boss is visible below the damper in 0418.
            hub = c + .002 * Z
            for sign in (-1, 1):
                cheek = hub + sign * .012 * X
                part("BluedSteel", "FootEars").box(cheek, (.003, .041, .024), .001)
                part("Brushed", "FootBolts").bar(cheek, cheek + sign * .004 * X, .006, 8)
            part("Brushed").bar(hub - .017 * X, hub + .017 * X, .0035, 8)
    # The cross rod sits just above the rollers. Follow its bent release wire
    # up to the middle of the spool-shaped grip in 0418.
    if side > 0:
        front -= .041
    rod = np.array([side * .255, front, -.541])
    part("Alloy").bar(rod - .139 * X, rod + .139 * X, .004)
    for sign in (-1, 1):
        part("Retainer").bar(rod + sign * .128 * X, rod + sign * .061 * X, .006)
    handle = np.array([side * .2722, front - .0022, -.485])
    part("Brushed").box(handle - .011 * Y + .042 * Z, (.011, .004, .087), .001, 2,
                        (X, unit(Y + .262 * Z), unit(Z - .262 * Y)))
    part("BlackGloss").revolve(handle, unit(X + .045 * Y - .16 * Z), [(-.040, .014), (-.037, .015),
        (-.027, .010), (-.020, .009), (.020, .009), (.027, .010), (.037, .015), (.040, .014)])
    part("Alloy").bar(handle - .005 * X, handle + .005 * X, .0105)
    for offset in (.061, -.044):
        part("BluedSteel").bar(rod + side * offset * X, handle + .14 * offset * X, .0025, 8)
    if side < 0:
        # Inboard crank on the pilot side only. The other foot has a cable loop.
        pivot = np.array([-.134, front - .0273, -.520])
        arm = smooth_curve([pivot, pivot + .074 * Y + .012 * X - .006 * Z,
                            pivot + .096 * Y + .007 * X - .008 * Z,
                            pivot + .114 * Y - .041 * X, pivot + .140 * Y - .0439 * X], 24)
        part("BlackGloss").sweep(arm, 1., Z, section=rounded(.021, .016, .005, 3))
        part("BluedSteel").bar(pivot - .012 * X, pivot + .026 * X, .011)
        part("Retainer").bar(arm[-1] - .021 * Y, arm[-1], .012)
        part("Alloy").revolve(arm[-1], Y, [(-.003, .0121), (.001, .0121),
                                           (.002, .0105), (.001, .009), (.0004, .008)], 16)
    else:
        # The black box behind the inboard foot and the cable hanging
        # below the cross rod appear in 0419. Depth follows the rail.
        box = np.array([.246, -.065, -.526])
        part("Scuffed").box(box, (.098, .046, .069), .005, 3, bevel=.003)
        part("Retainer").box(box + .024 * Y, (.088, .004, .058), .001, 2)
        plug = box + .049 * X + .007 * Y
        part("Brass").bar(plug, plug + .005 * X, .006, 12)
        lead = [plug, (.301, -.046, -.542), (.315, -.037, -.528), (.365, -.008, -.458)]
        part("Runner").sweep(smooth_curve(lead, 20), .0025, Z, 8)
        cable = [rod - .12 * X, (.189, .024, -.548), (.236, .015, -.578),
                 (.228, .034, -.578), (.279, .037, -.578), (.359, .018, -.565),
                 (.365, -.013, -.529), plug]
        part("Yoke").sweep(smooth_curve(cable, 38), .0022, Z, 8)
        part("Retainer").bar(rod - .105 * X, rod - .072 * X, .007, 10)
    part("Scuffed").box((x, station, -.394), (.363, .401, .029), .010, 4, bevel=.005)


def seat_pair(assembly, front, pilot_advance=0.):
    """Install a complete seat in its rail frame. Only the carriage uses the detent."""
    path = "Cabin/" + ("FrontSeats" if front else "RearBench")
    group = assembly.group(path)
    anchor = FLOOR_FRAME if front else (FLOOR + .536)*Z

    def part(material, name=None):
        assembly.origins[path + "/" + (name or material)] = anchor
        return group(material, name)

    y = -.787
    height = .555 if front else .505
    if not front:
        cushion(part("Leather"), np.array([0, y, -.324]), .830, .374, .141)
        cushion(part("Leather"), np.array([0, -1.054, -.020]), .825, height, .139, back=True)
        # Soft rear apron visible between the two split pads.
        part("Leather").box((0, -.992, -.311), (.800, .148, .102), .032, 4, bevel=.014)
        part("WindowTaupe").box((0, y, -.436), (.752, .359, .128), .021, 4, bevel=.009)
    for side in (-1, 1):
        if front:
            # Seats independently slid aft on the two pairs of tracks in 0399.
            y = -.186 + pilot_advance if side < 0 else -.161
        x = side * (.225 if front else .168)
        back = np.array([x, y - .304, .001] if front else [x, -1.054, -.020])
        if front:
            support(part, x, y)
            cushion(part("Sheepskin"), back, .419, height, .122, back=True, fleece=True,
                    binding=part("FurBinding"), fringe=part("Sheepskin", "BackNap"))
            cushion(part("SeatPile"), np.array([x, y, -.330]), .408, .479, .171,
                    fleece=True, fringe=part("SeatPile", "ApronNap"))
        stem = back.copy()
        if front:
            stem[0] = -.272 if side < 0 else .2694
            stem[1] -= .043 if side < 0 else .070
        else:
            stem[0] = .240 if side > 0 else -.176
            stem[1] += .026 if side > 0 else .052
        headrest(part, stem, height)
        restraints(part, side, front, y)

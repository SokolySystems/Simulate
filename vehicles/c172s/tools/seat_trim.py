"""172S cushions, restraints and seat hardware. Dimensions estimated from 0399–0400 and 0418–0419."""

import c172_upholstery as pattern
import numpy as np
from cabin_stations import PANEL_ADVANCE, RISE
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
        # Two strips of hide meet on a straight seam across the shoulder.
        join_weight = np.exp(-(join / .032)**2)
        bulge += (.011 - bulge) * join_weight
        bulge += .010 * (1 - saddle) * (1 - join_weight)
        bulge -= .012 * np.exp(-((v - .225) / .070)**2)
        bulge += .008 * saddle * np.exp(-((v + .192) / .047)**2)
    gather = 0.
    for corner in (inner, centre, outer):
        du, dv = x - corner, v - across
        # Fine diagonal compression ahead of the stitch.
        gather += .0015 * np.cos(450 * (du - .27 * dv)) * np.exp(-((du + .5 * dv)**2 + dv**2) / .002)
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
        u *= 1 - .046 * np.exp(-((x - outer) / .050)**2)
        v += .002 * saddle * np.cos(np.pi * v / (2 * half[1]))
        v += .052 * abs(warp) * np.exp(-((v + .145) / .080)**2)
        # The pan drops towards the lap belt and sweeps forward round each thigh.
        bulge += .14 * (v - across) - .013
        v += .009 * warp * np.sign(u) + (.052 + .024 * saddle) * np.exp(-((v - half[1]) / .079)**2)
        bulge += .003 + .18 * np.minimum(v - across, 0.)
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
        u, v, pad = leather(u, v.copy(), across, half, not back)
    edge = np.clip(1 - rim / .054, 0, 1)
    height = depth / 2 - .051 * (1 - np.sqrt(1 - edge**2))
    height += np.minimum(1, rim / .031) * pad
    if back and not fleece:
        height -= .040 * np.exp(-((v - .229) / .048)**2) * np.minimum(1, rim / .025)
    if fleece and not back:
        # The cover rounds off above the gap over the bottle and hangs
        # further down at mid-span than over either frame tube.
        u *= 1 - .027 * (u / half[0])**4
    if not fleece:
        # Shape each hide before joining the rolled boundary to the skirt.
        raw_x, raw_y = np.moveaxis(face, -1, 0)
        if back:
            top = np.exp(-((raw_y - .231) / .067)**2 - (raw_x / .146)**4)
            height -= .0174 * top
            v += .0079 * top
            u -= (-.00096 + .00217 * raw_x / .072) * top
            band = np.exp(-((raw_y + .069) / .051)**2)
            u -= np.sign(u) * .00876 * band * np.exp(-((abs(raw_x) - .180) / .061)**2)
            height += .01826 * band * np.exp(-((abs(raw_x) - .285) / .060)**2)
            v += .00138 * band
            # The near lumbar roll settles over the lap web. Bring
            # the toe forward to meet the seat instead of exposing the apron.
            knee = np.clip((.025 - raw_y) / .225, 0., 1.)
            height += .039 * knee**2
            # Tuck the central roll back where it touches the lap web.
            heel = np.exp(-(raw_x / .064)**4)
            height -= .045 * knee**2 * heel
            v -= .026 * knee**2 * heel
            # Lay the split on the rising side of the centre roll. The
            # lumbar seams splay below the shoulder panels in 0400.
            spread = np.clip((.185 - raw_y) / .254, 0., 1.)
            spread *= np.clip((raw_y + .290) / .13, 0., 1.)
            u += spread * np.interp(raw_x, [0., .072, .178, .284, .4125],
                                    [0., .026, .054, .038, 0.])
            v -= band * np.interp(raw_x, [0., .072, .178, .284], [0., .004, .010, .003])
            height += band * np.interp(raw_x, [0., .072, .178, .284], [0., -.004, .003, .002])
            # Pull the shoulder seam straight, then gather the lower
            # panel into the bead above the lap strap.
            height += (.087 - height) * np.exp(-((raw_y + .069) / .016)**2) * (
                1 - np.exp(-(raw_x / .094)**4))
            height += .0018 * np.exp(-((raw_y + .074) / .003)**2)
            v -= .025 * np.clip(raw_x / .075, 0., 1.) * band
            u -= .0035 * band * np.exp(-((raw_x + .153) / .060)**2)
            # Splay the seam towards the buckle at the near lumbar fold.
            pull = np.exp(-((u - .145) / .065)**2 - ((v + .108) / .061)**2)
            u += .0035 * pull
            height -= .0028 * pull
            v += .0025 * pull
        else:
            # The near place has a shorter front roll and a lower crown.
            near = np.clip(-raw_x / .08, 0., 1.)
            u += np.interp(raw_x, [-.415, -.284, -.178, -.072, 0.], [0., -.023, -.036, -.040, 0.])
            v += np.interp(raw_x, [-.284, -.178, -.072, 0.], [0., .009, -.002, 0.])
            height -= .007 * near * np.exp(-((raw_y - .067) / .073)**2)
            v += .013 * near * np.exp(-((raw_y - .067) / .090)**2)
            height -= .012 * near * np.exp(-((raw_y - .010) / .11)**2)
            v += .0142 * np.exp(-((raw_y - .067) / .071)**2 - ((abs(raw_x) - .072) / .097)**2)
            # Bow the edge of the thigh panel into the front roll.
            cross = np.exp(-((raw_y - across) / .065)**2)
            v += (.003 - .011 * near) * cross
            # The seam turns out towards the edge of each front roll.
            u += .0029 * np.exp(-((raw_y - across) / .115)**2)
            height += .002 * near * cross
            # The far front roll turns under the side bolster in 0400.
            turn = np.exp(-((u - .256) / .056)**2 - ((v - .100) / .052)**2)
            v += .0044 * turn
            height += .0023 * turn
            crease = np.exp(-((u + .083) / .021)**2)
            v += crease * np.interp(v, [-.08, .016, .077, .144, .187],
                                     [0., -.004, .0035, .003, 0.])
            height += .002 * np.exp(-((raw_y - across - .006) / .003)**2)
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
    front = back[1] > -.9
    if front:
        gather *= 0.
        head += .0026 * np.sign(back[0]) * X + .0014 * Y
    profile = [(.128, .10), (.127, .33), (.126, .71), (.124, .89), (.120, .95),
               (.115, .98), (.106, 1.), (.073, 1.035), (.039, 1.046)]

    def ring(side, d, scale):
        along = side * d
        if front:
            return head + 1.038 * along * X + scale * section
        tilt = along * np.sign(back[0]) / .121
        centre = head + along * X + (.004 + .017 * tilt) * Y - .001 * Z
        return centre + (scale + gather * np.exp(-((d - .116) / .026)**2)) * section * [1, 1, 1.09]

    part("PearlHide" if front else "Leather", "Headrests").loft([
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
        belt(part, [(.0083 - side * .034, -.4373 - PANEL_ADVANCE, .5986),
                    (.0083 - side * .026, -.449 - PANEL_ADVANCE + side * .014, .5738),
                    (.0119 + side * .011, -.516 - PANEL_ADVANCE + side * .025, .5188)] +
             [(side * x, y + station, z) for x, y, z in (
            (.076, -.330, .290),
            (.077, -.264, .287), (.066, -.231, .249), (.067, -.204, .169),
            (.062, -.193, .060), (.068, -.127, -.062), (.078, -.078, -.172), (.047, -.035, -.199))], width=.048)
        guide = np.array([side * .076, station - .330, .290])
        u, v = rounded(.082, .063, .017, 4).T
        part("WindowTaupe").sweep(guide + np.outer(u, X - .30 * side * Z) + np.outer(v, Y),
                                  .008, Z, 10, closed=True)
        part("WindowTaupe").bar(guide - .021 * Y, guide - .092 * Y - .020 * Z, .006)
        latch = np.array([side * .044, station - .029, -.214])
        part("Webbing").box(latch - .066 * Z, (.026, .034, .121), .005, 3)
        part("AnodizedBlack").box(latch, (.034, .043, .055), .006, 4, bevel=.003)
        part("Red").box(latch + .027 * Z, (.024, .027, .007), .002, 3, bevel=.001)
        part("Brushed").box(latch + .035 * Z, (.017, .005, .016), .002, 3)
    else:
        # The two loose tongues rest at different distances from the bolster.
        offset = .096 if side < 0 else 0.
        belt(part, [(side * x, y, z) for x, y, z in (
            (.338, -1.137, .191), (.312 + offset * .42, -1.053, .221),
            (.281 + offset * .70, -.977, .205), (.265 + offset, -.949, .151),
            (.263 + offset, -.945, .094), (.257 + offset, -.945, .036),
            (.247 + offset, -.932, -.042), (.253 + offset, -.925, -.066),
            (.291 + .68 * offset, -.906, -.121), (.318 + .52 * offset, -.887, -.182),
            (.338 + .35 * offset, -.883, -.243))])
        # Stitched return above the tongue. Leave the latching slot open.
        trim = part("AnodizedBlack")
        tongue = np.array([side * (.237 + offset), -.920, -.065])
        trim.box(tongue + .012 * side * X, (.023, .010, .036), .002)
        trim.box(tongue - .015 * side * X, (.006, .009, .034), .002)
        for sign in (-1, 1):
            trim.box(tongue - .007 * side * X + sign * .014 * Z, (.017, .009, .007), .002)
            part("Piping").bar((side * (.238 + offset), -.942, sign * .004 + .031),
                               (side * (.276 + offset), -.942, sign * .004 + .031), .0008, 6)
        if side < 0:
            # Fit the front edge of the web independently of the
            # bolster. It crosses the seam of the thigh panel in 0400.
            web = [(0., -.8745, -.241), (-.059, -.863, -.2411), (-.145, -.8672, -.2701),
                   (-.196, -.8617, -.2547), (-.220, -.868, -.266)]
            size = (.052, .052, .040)
        else:
            web = [(0., -.8745, -.241), (.040, -.871, -.251), (.081, -.873, -.261),
                   (.123, -.878, -.269), (.162, -.886, -.271)]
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
        part("Runner").box(p + .010 * Z, (.012, .750, .005), .0015, 3)
        groove = p + .005 * Z + side * .009 * X
        part("Retainer", "TrackGroove").box(groove, (.0042, .748, .00065), .0002)
        for sign in (-1, 1):
            a = p + sign * .0057 * X + .0123 * Z
            part("Chrome", "RunningEdge").bar(a - .374 * Y, a + .374 * Y, .00087, 8)
            # Turn the carpet into the channel. A dark binding and
            # broken, polished streaks follow the direction of travel.
            b = p + sign * .0188 * X - .003 * Z
            part("Binding", "RailWelt").bar(b - .372 * Y, b + .372 * Y, .0034, 10)
        rng = np.random.default_rng(418 if dx < .2 else 419)
        for _ in range(42):
            u, v = rng.uniform([-.006, -.375], [.006, .295])
            a = p + u * X + v * Y + .01249 * Z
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
                            pivot + .168 * Y - .041 * X, pivot + .2017 * Y - .0439 * X], 24)
        part("BlackGloss").sweep(arm, 1., Z, section=rounded(.021, .016, .005, 3))
        part("BluedSteel").bar(pivot - .012 * X, pivot + .026 * X, .011)
        part("Retainer").bar(arm[-1] - .021 * Y, arm[-1], .012)
        part("Alloy").bar(arm[-1], arm[-1] + .001 * Y, .009)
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
    anchor = RISE*Z + (PANEL_ADVANCE if front else 0.)*Y

    def part(material, name=None):
        assembly.origins[path + "/" + (name or material)] = anchor
        return group(material, name)

    y = -.787
    height = .555 if front else .505
    if not front:
        cushion(part("Leather"), np.array([0, y, -.324]), .830, .374, .141)
        cushion(part("Leather"), np.array([0, -1.054, -.036]), .825, height, .139, back=True)
        # Soft rear apron visible between the two split pads.
        part("Leather").box((0, -.992, -.311), (.800, .148, .102), .032, 4, bevel=.014)
        part("WindowTaupe").box((0, y, -.452), (.752, .359, .158), .021, 4, bevel=.009)
    for side in (-1, 1):
        if front:
            # Seats independently slid aft on the two pairs of tracks in 0399.
            y = -.186 + pilot_advance if side < 0 else -.161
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

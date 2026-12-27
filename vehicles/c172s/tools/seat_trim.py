"""172S cushions, restraints and seat hardware. Dimensions estimated from 0399–0400 and 0418–0419."""

import c172_upholstery as pattern
import numpy as np
from cabin_stations import FLOOR_FRAME, FLOOR, carpet, survey_y
from surfaces import CABIN_COLOURS, RELIEF, FINISHES, X, Y, Z, circle, frame as tube_frame, rounded, smooth_curve, triangles, unit, weighted_normals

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
    # 0400 shows the outboard insert terminating at the shoulder.
    # The centre bolster continues up to the headrest piping.
    edge = abs(x-outer) if base else np.hypot(x-outer, np.maximum(v-across, 0))
    seam = np.minimum.reduce([abs(x-inner), edge, pleat, shoulder])
    crown = np.exp(-(x/(inner+.005))**4)
    ends = 1 - np.exp(-(x/.298)**8)
    broad = .5 + .5*np.tanh((v-across)/.027)
    gather = np.sin(365*(x-.31*v)) * np.exp(-(seam/.021)**2 - ((v-across)/.036)**2)
    # Fold the hides into the joint. The narrow throat opens into a
    # compressed shoulder with no raised cord along either tangent.
    depth = .0039*np.exp(-(seam/.0037)**2) + .0086*np.exp(-(seam/.021)**1.55)
    contact = seam <= .0017
    if base:
        pad = .006 + .052*crown + .022*ends + .030*broad + .062*v - .11*across
        pad -= .012*np.exp(-((v+.055)/.095)**2)
        # The front rolls turn around the tangent of the thigh support.
        length = .078*np.exp(-((v-half[1])/.084)**2)
        v = v + length + .011*(1-crown)*np.cos(np.pi*v/(2*half[1]))
        u = u*(1+.05*np.exp(-(x/.26)**4))
        # The thigh insert turns under with a broader radius on the
        # right. Keep the pleats in contact with the transverse seam.
        v -= .011*np.exp(-((v-across)/.083)**2)
        # The ends of the thigh panel fall away from the plumped
        # middle. The forward roll meets the shoulder of the belt.
        pad += .016*np.exp(-((x-.284)/.073)**2 - ((v-.102)/.068)**2)
        pad -= .015*np.exp(-((x-.086)/.072)**2 - ((v-.129)/.064)**2)
        pad += .012*np.exp(-((x-.22)/.12)**2)
        # The near thigh pleat opens towards the outer edge of
        # the cushion. Ease the insert into the high centre roll.
        port = .5 - .5*np.tanh(u/.052)
        fold = np.exp(-((x-.09)/.091)**2)
        ease = np.exp(-((v-.037)/.130)**2)
        pad += (.016*fold + .004)*ease*port
        starboard = 1 - port
        pad += .002*ease*starboard
        # Fill the crown between the two thigh rolls. The leather
        # pulls back around the front corners of the inset.
        pad += .012*np.exp(-((v-.115)/.083)**2 - (x/.067)**2)
        pad -= .004*np.exp(-((x-.151)/.042)**2)*port*ease
        v += (.010*fold - .016*np.exp(-((x-.194)/.054)**2))*port*ease
        # The centre roll narrows to starboard. The longer port
        # insert draws its transverse seam aft across the middle.
        bow = np.exp(-((x-.124)/.033)**2)
        v -= .011*bow*port*ease
        u += (.005*fold-.003*np.exp(-((x-.186)/.035)**2))*port*ease
        u -= (.005+.015*np.exp(-((x-.086)/.059)**2))*starboard*ease
        # Round the port bolster out to its piping at the inset.
        piping = np.exp(-((x-inner)/.055)**2)*port
        u += .003*piping
        v -= .005*piping*ease
        pad += .002*piping
        # The far insert tapers around the front radius. Make the
        # starboard bolster high at the nose and low at the T.
        far = np.exp(-((u-.285)/.092)**2)
        nose = .5 + .5*np.tanh((v-.153)/.044)
        pad += far * (.047*nose - .005)
        # The short highlight above the T comes from the return of
        # the side roll into the flatter seating insert (0400).
        pad += .0045*np.exp(-((u-.315)/.042)**2 - ((v-.071)/.077)**2)
        u += far * (.020*nose - .004)
        # Lower the tangent of the thigh roll as it turns forward.
        arc = np.exp(-((u+.048)/.024)**4)
        pad -= .010 * arc * np.tanh((v-.160)/.068)
        # Ease the far side of the centre bolster into the belt.
        shoulder = np.exp(-((u-.079)/.076)**2)
        pad += .005 * shoulder * np.exp(-((v+.012)/.099)**2)
        pad -= .018 * shoulder * np.exp(-((v-.118)/.065)**2)
        u += .003 * shoulder * np.exp(-((v+.009)/.124)**2)
        # Let the front edge of the insert tuck into the bolster,
        # sweeping forward again as it reaches the side cushion.
        u += ease*(.013*np.exp(-((u-.171)/.064)**2) - .006*piping)
        v += .007*ease*np.exp(-((u+.143)/.072)**2)
        pad += .035*np.exp(-((u-.259)/.083)**2-((v+.043)/.086)**2)
        pad += .008*np.exp(-((u-.277)/.079)**2-((v-.040)/.088)**2)
        # Roll the inner thigh down towards the forward apron.
        pad -= .012*np.exp(-((u-.082)/.067)**2-((v-.213)/.060)**2)
        u -= .007*np.exp(-((u-.080)/.065)**2-((v-.213)/.067)**2)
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
        # Ease the transverse seam up over the starboard bolster.
        # Its two T junctions in 0400 sit at different heights.
        weld = np.exp(-((v-across)/.096)**2)
        v -= .012*np.tanh(u/.059)*weld
        # The transverse seam starts at the parked tongue, climbing
        # over the outer shoulder before falling into the centre roll.
        v += weld*(.029*np.exp(-((u+.265)/.050)**2) + .004*np.exp(-((u-.075)/.020)**2))
        v += weld*(.013*np.exp(-((u-.250)/.052)**2) - .0095*np.exp(-((u-.149)/.048)**2))
        u += .022*weld*np.exp(-((u-.277)/.061)**2)
        u -= .005*np.exp(-(x/.133)**4)*weld
        pad += .006*weld*np.exp(-((x-.124)/.12)**2)
        # The centre insert follows the loaded bolster, then bends
        # round the headrest foot. Ease both joins towards the lap.
        centre = np.exp(-((x-inner)/.066)**2)
        arc = .010*np.exp(-((v-.052)/.154)**2)
        arc += .015*np.exp(-((v-.158)/.056)**2)
        arc -= .010*np.exp(-((v-.214)/.034)**2)
        # The near seam turns out beneath the headrest. Tighten
        # the small-radius return only on that side of the join.
        near = .5 + .5*np.tanh(u/.036)
        arc += near*(.003*np.exp(-((v-.110)/.022)**2) - .004*np.exp(-((v-.158)/.023)**2)
                     + .018*np.exp(-((v-.210)/.021)**2))
        # The inside edge draws in at the shoulder, running nearly
        # straight past the bulge before it meets the headrest.
        arc -= near*(.0022 + .0046*np.exp(-((v-.176)/.035)**2))*np.exp(-((v-.161)/.085)**4)
        u += centre*arc
        # A gathered flank turns into the throat on the high side
        # of each bolster. Avoid a highlight on the bottom of the fold.
        flank = np.exp(-((x-inner+.012)/.012)**2)
        pad += .004*flank*np.exp(-((v-.126)/.140)**2)
        depth += .0038*np.exp(-((x-inner)/.004)**2)*np.exp(-((v-.146)/.120)**2)
        pad -= .005*centre*np.exp(-((v-.175)/.047)**2)
        v += weld*(.001*np.exp(-((u-.154)/.066)**2) - .004*centre)
        # The inset pleat approaches the transverse join on a curve.
        u -= .009*np.exp(-((u-.194)/.048)**2-((v+.107)/.095)**2)
        # Round the top edge towards the headrest piping.
        v += .005*near*np.exp(-((u-.144)/.078)**2-((v-.212)/.045)**2)
        # Let the lower seam follow the contact with the lap belt.
        u -= .035*np.exp(-((u-.095)/.078)**2-((v+.194)/.080)**2)
    # Both inserts run about 10 mm to port in 0400. The back pattern
    # is cut looking aft. Ease the seam back into the fixed outer piping.
    u = u + (-.010 if base else .010)*np.exp(-(x/.22)**4)
    # Small gathers run out into each cushion, avoiding a continuous
    # row of ridges on the seam itself.
    gather *= 1.-np.exp(-(seam/.009)**2)
    gather += .76*np.sin(148*v+37*u+1.7*np.sin(73*u))*np.exp(-((seam-.019)/.017)**2)
    pad += .006*np.exp(-((x-outer-.045)/.069)**2) * (1-broad)
    return u, v, pad + .00125*gather - depth, contact


def wool_course(half, radius):
    """Spend the stitches on the exposed field, keeping short chords at the turn."""
    roll = half - np.array([.057, .044, .030, .018, .009, .002, 0.])
    span = half - radius
    return np.r_[-roll[::-1], np.linspace(-span, span, 1+round(2*span/.0138)), roll]


def lock_height(u, v, back, hand):
    """Envelope of overlapping locks, compressed under the hips and between the shoulders."""
    # Positions on the cutting pattern, before rolling under or fitting the cover.
    # Stagger the courses and let the nap turn towards the centre of the worn area.
    x = u + .029*hand
    y = v + (.053 if back else -.025)
    wear = np.exp(-((u/.128)**2 + (y/(.164 if back else .142))**2))
    sweep = .009*np.sin(41*x+17*y) + .006*np.sin(67*y-14*x)
    t = y + sweep - .021*wear
    across = x + .005*np.sin(38*y+53*x) + .003*np.cos(82*t)
    # The low compressed envelope belongs to the padding. The pile
    # shader parts the individual locks above this broad worn surface.
    mat = .55*np.cos(88*t+51*x) + .45*np.sin(107*across-64*y)
    return (1.-.70*wear)*.0013*mat - .003*wear


def free_edge(distance, phase):
    """Nonperiodic variation of the bound edge, about a millimetre either way."""
    t = distance + .008*np.sin(23*distance+phase)
    return .00075*np.sin(53*t+phase) + .00034*np.cos(117*t-2.*phase)


def raise_pile(points, faces, centre, back):
    """Displace the cut and wrapped cloth along its normals, including the turn under."""
    # Each clump is a smooth cap in seat space. Vary centre, width and
    # height independently, letting neighbours overlap across the binding.
    normal = weighted_normals(points, faces)
    local = points - centre
    q = local / .018 + np.sign(centre[0]) * np.array([3.4, 1.8, 4.6])
    cell = np.floor(q)
    height = np.zeros(len(q))
    for offset in np.ndindex(2, 2, 2):
        site = cell + offset
        seed = site @ np.array([12.9898, 78.233, 37.719])
        random = np.mod(np.sin(seed[:, None] + np.arange(5)) * 43758.5453, 1.)
        d = q - site - .32*(random[:, :3] - .5)
        r2 = np.sum(d*d, axis=1) / (.65 + .19*random[:, 3])**2
        height += (.6 + .8*random[:, 4]) * np.maximum(0., 1. - r2)**2
    # Flatten the body print, leaving the outer locks full. Compress
    # the two contacting aprons together over the last centimetre.
    span = local[:, 2 if back else 1]
    pressure = np.exp(-((local[:, 0]/.143)**2 + (span/.167)**2))
    lift = .0033*np.tanh(2.*(height-.36)) * (1. - .53*pressure)
    if back:
        # The outside line is the padded return under the tips.
        # Do not silhouette every lock on the coarse foam mesh.
        lift *= .40 - .15*np.clip((abs(local[:, 0])-.12)/.08, 0., 1.)
    else:
        # The hanging edge is a dense binding. Suppress high ridges on
        # its widely spaced courses and let the turned selvage define it.
        lift *= .11 + .70*np.clip((local[:, 2]+.06)/.087, 0., 1.)
        lift *= np.clip((abs(points[:, 0])-.004)/.013, 0., 1.)
    raised = points + normal*lift[:, None]
    return raised, unit(normal + .37*weighted_normals(raised, faces))


def fringe(mesh, points, normals, selvage, centre):
    """Closed tapered bunches rooted on the rolled selvage, in seat space."""
    # Select by length around the actual displaced course, so the end
    # of a straight run has the same density as a compressed corner.
    root = selvage
    a, b = points[root], points[np.roll(root, -1)]
    weight = np.linalg.norm(b-a, axis=1)
    weight *= a[:, 2] > centre[2]-.15
    weight *= abs(a[:, 0]) > .002
    count = 35
    rng = np.random.default_rng(42 + int(centre[0] > 0))
    r, s, t, w = rng.random((4, count))
    cdf = np.cumsum(weight)
    x = (np.arange(count)+.08+.84*r)*cdf[-1]/count
    i = np.searchsorted(cdf, x)
    tangent = unit(b[i]-a[i])
    f = (1.-(cdf[i]-x)/weight[i])[:, None]
    normal = unit((1.-f)*normals[root[i]] + f*normals[np.roll(root,-1)[i]])
    base = a[i] + f*(b[i]-a[i]) - .00028*normal
    u = unit(np.cross(normal, tangent))
    v = np.cross(normal, u)
    tip = base + (.00046+.00027*t[:, None])*normal + .0012*(s[:, None]-.5)*v
    radius = (.00021+.00018*w[:, None])
    axis = unit(tip-base)
    v = np.cross(axis, u)
    radial = [np.cos(q)*u + np.sin(q)*v for q in (0., 2*np.pi/3, 4*np.pi/3)]
    roots = [base + radius*d for d in radial]
    shade = np.stack([*(unit(d-.12*axis) for d in radial), axis], axis=1)
    vertices = np.stack([*roots, tip], axis=1).reshape(-1,3)
    faces = np.array([[0,2,1],[0,1,3],[1,2,3],[2,0,3]]) + 4*np.arange(count)[:,None,None]
    mesh.add(vertices, faces.reshape(-1,3), shade.reshape(-1,3))


def cushion(mesh, centre, width, length, depth, back=False, fleece=False, frame=BACK, crease=None):
    """Closed cushion with a rolled edge. The covering follows the crown into each fold."""
    a, b, n = frame if back else (X, Y, Z)
    half = np.array([width, length]) * .5
    radius = .071
    across = -.084 if back else .079
    seams = BACK_SEAMS if back else BASE_SEAMS
    marks = [[], []] if fleece else [np.r_[-np.array(seams)[::-1], seams], [across]]
    if fleece:
        grid = [wool_course(h, radius) for h in half]
    else:
        grid = [pattern.stations(h, radius, lines) for h, lines in zip(half, marks)]
        # Retain the throat and flanks of the fold, with broader fields
        # between them. Do not carry redundant courses around the back.
        for i, (h, lines) in enumerate(zip(half, marks)):
            weld = np.abs(grid[i][:,None]-lines).min(axis=1)
            # The two lips bound a flat 2.2 mm floor in the fold.
            keep = ((weld > .0001) & (weld < .0013)) | (abs(weld-.0055) < .0001) | (weld > .009)
            keep &= ~np.isclose(h-abs(grid[i]), .010)
            keep &= ~np.isclose(h-abs(grid[i]), .019)
            keep &= ~np.isclose(h-abs(grid[i]), .034)
            grid[i] = grid[i][keep]
        if back:
            # The return would span two long chords at the shoulder.
            grid[1] = np.sort(np.r_[grid[1], .129, .161, .173, .199])
    xy = np.stack(np.meshgrid(*grid, indexing="ij"), axis=-1)
    face = pattern.round_corners(xy, half, radius)
    u, v = np.moveaxis(face, -1, 0)
    rim = np.maximum(0, pattern.rim_distance(face, half, radius))
    if fleece:
        # Keep broad foam pressure below the curled surface pile.
        pad = .016 + .012 * (u / half[0])**2 - .011 * (v / half[1])**2
        hand = np.sign(centre[0])
        pad += lock_height(u, v, back, hand)
        # Vary the cover edge as well as its pile. Sides otherwise read
        # as perfectly smooth foam at a grazing angle.
        side = np.clip((half[1] - abs(v) - radius) / .045, 0, 1)
        end = np.clip((half[0] - abs(u) - radius) / .045, 0, 1)
        lobes = np.sin(76*v+.8*np.cos(57*v)) + .46*np.cos(129*v+1.2)
        u = u * (1 + side * (.00064*lobes + (.029 if back else .009)))
        v = v * (1 + end * (.0018*np.cos(91*u)+.0014*np.sin(66*u+.8)))
        u += free_edge(v, hand) * (u / half[0])**5
        v += free_edge(u, 2*hand) * (v / half[1])**5
        if back and centre[0] > 0:
            # The low guide wraps around a cutaway at the inner shoulder
            # in 0400. Roll the cover under its foot and the headrest.
            shoulder = np.clip((v-.044)/.209, 0., 1.)
            shoulder = shoulder**2 * (3 - 2*shoulder)
            inner = np.clip((u+.075)/(.075+half[0]), 0., 1.)
            u -= .092 * shoulder * inner
            v -= (.032 + .059*inner**2) * shoulder
    else:
        u, v, pad, contact = leather(u, v.copy(), across, half, not back)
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
    crown_ring = ring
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
            layer[:, 2] += .00036 * np.sin(143 * layer[:, 0])
            round_apron(layer, centre)
        # Pull the apron under the rounded inboard corner of the pad.
        inner = np.clip(-np.sign(centre[0])*(points[-3][:,0]-centre[0])/half[0], 0., 1.)
        front = np.clip((points[-3][:,1]-centre[1])/half[1], 0., 1.)
        points[-3][:,0] -= np.sign(centre[0])*.041*inner**3
        points[-3][:,1] -= .039*inner**1.7*front**2
        # Carry some of the flare up to the preceding ring.
        points[-2][:, :2] = .52 * points[-2][:, :2] + .48 * points[-1][:, :2]
        points[-2][:, 1] -= .016*inner**2*front**2
        points[-2][:, 2] = np.maximum(points[-2][:, 2], points[-1][:, 2] + .009)
        ring = return_roll(points, faces, ring, centre, inner, front, crown_ring)
    if fleece and back:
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
            if centre[0] > 0:
                # Fleece continues aft below the guide, around the
                # tubular frame, up to the binding behind the shoulder.
                fullness = np.interp(t, [-.13,.03,.115,.17,.24], [0,.017,.037,.026,.017])
                shift -= fullness * (1-outside) * (1. - .6*inside**3)
                shift -= .082 * np.exp(-((t-.045)/.127)**2) * inside**1.5
                shift += .012 * np.exp(-((t-.232)/.035)**2) * inside
                # Gather at the shoulder, above the straight fall of the skirt.
                shift -= .016 * np.exp(-((t-.133)/.051)**2) * inside
                # Full fleece over the front of the shoulder. Tuck the
                # rear skirt behind the frame below the lumbar pad.
                face = (vertices-centre) @ n
                shift += .031*np.exp(-((t-.145)/.095)**2) * np.clip((face+.052)/.105, 0., 1.)
                # Pull the lower skirt towards the seat under the
                # shoulder, leaving the gathering at the top free.
                shift += .016*np.exp(-((t+.069)/.119)**4)*inside**2
                shift -= .044*np.exp(-((t+.141)/.094)**2)*inside**2
                shift -= .006*np.exp(-((t-.191)/.042)**2)*inside
                shift += .012*np.exp(-((t-.042)/.041)**2)*inside
            else:
                # The pilot cover wraps behind the outer bolster in 0399.
                shift -= .033 * np.exp(-((t-.089)/.192)**2) * outside**2
                vertices = vertices - np.outer(outside**3 * .014*np.exp(-((t-.105)/.197)**2), X)
                vertices -= np.outer(.009*np.clip((t-.217)/.047, 0., 1.), b)
                # Loose skirt below the outer bolster, tucked in above
                # the lap belt and flaring towards the door at the base.
                skirt = outside**3 * np.clip((.068-t)/.188, 0., 1.)
                shift -= .052*skirt
                # The short pile lies over the form all the way down the
                # outer return. Retain its thickness below the short tips.
                shift -= outside**3 * (.0028 + .007*np.exp(-((t+.194)/.052)**2))
                vertices -= np.outer(.009*skirt, X)
                # The hoop bears down on the inboard shoulder. Ease the
                # cover under the rear tangent, leaving the web path free.
                height = np.clip((t-.145)/.113, 0., 1.)
                tuck = np.clip((vertices[:, 0]+.236)/.064, 0., 1.)
                seat = height**2*(3.-2.*height) * tuck**2*(3.-2.*tuck)
                vertices -= np.outer(.026*seat, Z)
            return vertices + np.outer(shift, Y)

        # Roll the top binding on an 18 mm cord. The intermediate
        # selvage below follows the diagonal of the quarter circle.
        shoulder, lip = points[-2:]
        crown = np.clip(((lip-centre) @ b-.156)/.062, 0., 1.)
        crown *= crown*(3.-2.*crown)
        shoulder += np.outer(.009*crown, -n)
        lip += np.outer(.009*crown, -b)
        points = [wrap(layer) for layer in points]
        # On the exposed side the long wool wraps almost to the back,
        # hiding the welt in the open-door view.
        outboard = np.clip(np.sign(centre[0])*(points[-2][:,0]-centre[0])/half[0], 0., 1.)
        points[-2] -= np.outer(.012 * outboard**3, n)
    underside = points[-1]
    if fleece:
        selvage = roll_hem(points, faces, ring, n, back)
    if fleece and back:
        back_return(points, faces, ring, n)
    elif fleece:
        # The free wool meets along the centre plane. Compress the last
        # lock width into a flat contact without crossing the plane when
        # either seat slides. The foam crown is outside this narrow band.
        for layer in points[1:]:
            x = layer[:, 0]
            x *= -np.expm1(-(x/.012)**2)
    vertices, indices = np.vstack(points), np.vstack(faces)
    normals = None
    if fleece:
        if not back and centre[0] < 0:
            # The loose pilot cover rounds over the leading edge of
            # the thigh support but draws back to the elastic below.
            x, y, z = vertices.T
            front = np.clip((y-centre[1])/.240, 0., 1.)
            lobe = np.exp(-((x+.248)/.147)**4)
            y += .068 * front**2 * lobe * (.5 + .5*np.tanh((z+.284)/.019))
        vertices, normals = raise_pile(vertices, indices, centre, back)
        underside = vertices[ring]
    elif crease is not None:
        # Binding pressed into the floor of the joint. Both skins
        # stay closed. Run the tape through the T without an overlap.
        dark = np.zeros(len(vertices), dtype=bool)
        dark[:u.size] = (contact & (rim > .011)).ravel()
        mask = dark[indices].all(axis=1)
        used, remap = np.unique(indices[mask].ravel(), return_inverse=True)
        top = remap.reshape(-1, 3)
        edges = np.stack((top, np.roll(top, -1, axis=1)), axis=-1).reshape(-1, 2)
        _, count = np.unique(np.sort(edges, axis=1), axis=0, return_inverse=True)
        l, r = edges[np.bincount(count)[count] == 1].T
        size = len(used)
        outline = triangles(r, l, l+size, r+size)
        tape = np.vstack([vertices[used]+d*n for d in (.0006, -.0004)])
        crease.add(tape, np.vstack((top, top[:, ::-1]+size, outline)))
    if fleece and back:
        fringe(mesh, vertices, normals, selvage, centre)
    mesh.add(vertices, indices, normals)
    if not (fleece and back):
        mesh.cap(underside[::-1])


def return_roll(points, faces, ring, centre, inner, front, crown_ring):
    """Compress the two fleece skirts where they meet, then turn the lips under."""
    side = np.sign(centre[0])
    start, shoulder, lip = points[-3:]
    # The loose pan covers span the gap between the frames. Form a
    # broad arc just above the hem, retaining independent carriage travel.
    weight = inner**3 * front
    shoulder[:,0] -= side*(.013 if side < 0 else .005)*weight
    shoulder[:,1] += .002*weight
    for row in (start, shoulder):
        x = side*row[:,0]
        row[:,0] = side*(.0006 + .003*np.logaddexp(0.,(x-.0006)/.003))
    # Ease the skirt around the compressed contact. The outside turns
    # under the thigh roll before it reaches the free tips. Stay on the
    # centreline tangent so there is no knife-edge where the hems meet.
    reach = np.exp(-(lip[:, 0]/.046)**2) * front
    # Feather the inner hem back into the contact patch before it
    # turns under. Keep the inside edge off the adjacent carriage.
    if side < 0:
        lip[:, 0] = -(.001 + .001*np.logaddexp(0., (-lip[:, 0]-.001-.002*reach)/.001))
    else:
        lip[:, 0] += .009*reach
    lip[:, 1] -= .003*reach
    if side < 0:
        lip[:, 2] += .0015*reach
        shoulder[:, 0] -= side*np.minimum(.002*weight, side*shoulder[:, 0]-.0006)
    else:
        lip[:, 2] -= .002*front**2
        shoulder[:, 2] -= .002*front**2
    # Vary the radius along the straight front. The largest radius
    # is where the load has compressed the two inside edges.
    arc = front**2 * (.003 + .001*inner**2)
    shoulder[:, 1] += arc
    turn = []
    for t in (.32, .62, .86):
        row = (1-t)**2*start + 2*t*(1-t)*shoulder + t**2*lip
        row[:, 1] -= .012*front**2*(1.-t)**2
        # Carry the locks around the apron, fading to the pressed
        # selvage where the two covers touch.
        row[:, 1] += front**2*(1.-inner**3)*np.sin(np.pi*t)*free_edge(row[:,0], 5*t)
        contact = side*row[:, 0] - (.003 if side < 0 else .001)*weight*np.sin(t*np.pi)
        row[:, 0] = side*(.0005 + .001*np.logaddexp(0., (contact-.0005)/.001))
        turn.append(row)
    # The fabric wraps the outer corner in a continuous arc. Redistribute
    # the existing courses on both sides of the knee, leaving the centre
    # split and gathered hem in their measured positions.
    outer = np.clip((side * start[:, 0] - .293) / .088, 0., 1.) * front**2
    blend = (outer**2 * (3. - 2.*outer))[:, None]
    knee = start.copy()
    upper = knee + .021*Z
    lower_edge = turn[0].copy()
    for row, t in zip((start, turn[0], turn[1]), (.18, .52, .95)):
        rounded_edge = (1-t)**2*upper + 2*t*(1-t)*knee + t**2*lower_edge
        row += blend * (rounded_edge - row)
    turn[2] += blend * .25 * (turn[1] - turn[2])
    # Roll the apron gradually from the crown to the tucked hem.
    # A single long face here was nearly tangent to the eye in 0418.
    weight = (front**3 * (1.-inner**2))[:, None]
    start -= weight * .006*Y
    for row, advance, rise in zip(turn, (.012, .010, .014), (.002, .005, .004), strict=True):
        row += weight * (advance*Y + rise*Z)
    lip += weight * (.006*Y + .004*Z)
    # The drawstring lifts the two inner hems unevenly and pulls
    # the free edge up between the front stays (0418 and 0419).
    for row, amount in ((turn[1], .38), (turn[2], .84), (lip, 1.)):
        x = row[:, 0]
        take_up = .0036*np.exp(-((x+.182)/.048)**2) - .0027*np.exp(-((x+.287)/.052)**2)
        take_up += .0046*np.exp(-((x+.026)/.009)**2) + .0019*np.exp(-((x-.037)/.015)**2)
        # Ease the elastic over the split and release it again at
        # the roll, so the selvage does not pull into a straight chord.
        take_up += .0031*np.exp(-((x+.006)/.006)**2) - .0021*np.exp(-((x+.020)/.007)**2)
        take_up -= .0019*np.exp(-((x+.035)/.006)**2)
        row[:, 2] += amount*front**2*take_up
    middle = .5*(points[0][crown_ring] + start) + .0018*weight*Y
    points[-3:-1] = [middle, start, *turn]
    del faces[-3:]
    lower = ring - 2*len(ring)
    faces.append(triangles(lower, np.roll(lower, -1), np.roll(crown_ring, -1), crown_ring))
    lower = lower + len(ring)
    for _ in range(len(turn)+2):
        upper = lower - len(ring)
        faces.append(triangles(lower, np.roll(lower, -1), np.roll(upper, -1), upper))
        lower = lower + len(ring)
    return lower - len(ring)


def round_apron(layer, centre):
    """Two independent hems measured across the seat in 0418 and 0419."""
    x, y, z = layer.T
    u = np.sign(centre[0]) * (x - centre[0]) / .204
    front = np.clip((y - centre[1]) / .235, 0., 1.)
    # The cover rolls back under the pan. The lower hem clears the
    # roller grip in 0418 and the two inboard rails in 0419.
    inside = np.clip(-u, 0., 1.)
    roll = front**3
    if centre[0] < 0:
        rise = .030 - .004*u - .011*u*u
        depth = .039 + .011*inside
    else:
        rise = .046 - .013*u*u
        depth = .040 + .002*inside
    # A loose inner skirt hangs below the stamped seat pan. Both
    # returns can be seen either side of the extinguisher in 0419.
    lobes = np.cos(69*x+17*y) + .51*np.sin(124*x-11*y)
    fall = np.cos(81*y+.85*np.cos(44*y)) + .5*np.cos(139*y)
    overhang = inside**2 * (.063 + .0015*fall)
    x -= np.sign(centre[0]) * (overhang + .005*u*roll)
    # Below the two compressed inner edges the hems almost touch.
    x[:] = np.sign(centre[0])*(.001 + .002*np.logaddexp(0., (np.sign(centre[0])*x-.001)/.002))
    # Turn the lower corner up toward the contact line, more on
    # the deeper pilot skirt. Retain the broad dip over each rail.
    z -= inside**3 * (.026 if centre[0] < 0 else .021)
    z += (.016 if centre[0] < 0 else .007) * np.exp(-(x/.022)**2)*front
    z += .002*front*np.exp(-(x/.046)**2)
    z -= .0008*fall*abs(u)**3 + front**3*(.004+.0006*lobes)
    y += .0007*lobes*roll
    y -= depth * roll
    z += front * rise + (1 - front) * .017
    # The pilot apron is gathered under the thigh roll. The elastic
    # clears the lever, easing at the centre split (0418 and 0419).
    if centre[0] < 0:
        gather = .0028 + .012*np.exp(-((x+.163)/.040)**2) + .010*np.exp(-((x+.263)/.054)**2)
        z += front*gather*np.clip((-x-.033)/.105,0.,1.)
        z -= .0047*front*np.exp(-((x+.018)/.010)**2)
        z += .0097*front*np.exp(-((x+.006)/.011)**2)
        z -= .0025*front*np.exp(-((x+.045)/.017)**2)
    else:
        z += front*(.005*np.exp(-((x-.045)/.019)**2) - .0059*np.exp(-((x-.018)/.014)**2))


def roll_hem(points, faces, ring, normal, back):
    """Turn the pile under in one continuous, light-receiving fringe (0399, 0418–19)."""
    shoulder, lip = points[-2:]
    path = .44 * shoulder + .56 * lip if back else .35 * shoulder + .65 * lip
    edge = np.roll(path, -1, axis=0) - path
    length = np.linalg.norm(edge, axis=1)
    # Subdivide the free edge only. The turned lip still shares the original
    # underside. Root individual loose ends on the intermediate course.
    if back:
        exposed = path[:, 2] > -.225
    else:
        # Continue the turned edge around the inner corners into the split.
        exposed = (path[:, 1] > path[:, 1].mean() + .084) & (abs(path[:, 0]) > .006)
    # The two aprons roll sharply under at the split. Bias the
    # sampling towards this arc and the free run below each thigh.
    pitch = .0048 if back else .00038 + .00059*np.clip((abs(path[:, 0])-.24)/.20, 0., 1.)
    count = np.where(exposed, np.ceil(length/pitch).astype(int), 1)
    start = np.cumsum(count) - count
    i = np.repeat(np.arange(len(ring)), count)
    index = np.arange(len(i))
    along = (index - start[i]) / count[i]
    # Follow the bound edge by arc length. A periodic envelope joins
    # across the closing segment. The fringe does not spike at stitches.
    arc = np.cumsum(length)[i] - length[i] * (1. - along)
    def wave(period):
        return arc * (2*np.pi*round(length.sum()/period) / length.sum())

    direction = unit(edge)
    tangent = direction + np.roll(direction, 1, axis=0)
    out = unit(np.cross(tangent, normal))
    outer = unit(out[i] + along[:, None] * (np.roll(out, -1, axis=0)[i] - out[i]))
    # Hermite interpolation keeps the underside round across the
    # change of stitch spacing at the inner corners.
    tangents = unit(tangent)
    f = along[:, None]
    fringe = path[i] + f * edge[i]
    fringe += f*(1.-f) * ((1.-f)*tangents[i] - f*np.roll(tangents,-1,axis=0)[i]
                          - (1.-2.*f)*direction[i]) * length[i,None]
    curl = np.sin(wave(.024) + .44*np.cos(wave(.051)))
    lift = .0023 + .00039*curl + .00018*np.sin(wave(.014))
    if not back:
        free = np.clip((abs(fringe[:, 0]) - .014) / .016, 0., 1.)
        free *= free*(3. - 2.*free)
        lift *= free
        fall = (.00337 + .00032*curl + .00016*np.sin(wave(.009))) * free
        # The compressed edge turns just under the two meeting covers.
        # Keep a shallow wave even where the aprons touch.
        close = 1. - free
        fall += close * (.00078 + .00032*curl + .00022*np.sin(wave(.006)))
        fringe -= fall[:, None] * normal
    else:
        # Carry the roll behind the last row of the side panel.
        fringe -= np.outer(.001 + .00038*curl, normal)
    # Short loose ends, rooted on the same course. Lean each tip
    # along the binding so no independent strand floats off the roll.
    seed = np.mod(np.sin(index*73.54+path[0, 0]*13.62)*41735.6, 1.)
    tips = exposed[i] * (.00034 if back else .00059) * seed**1.45
    if not back:
        tips *= free
    fringe += (lift+.53*tips)[:, None] * outer
    fringe += tips[:, None]*(.24*direction[i] - normal)

    # Stitch both courses to the same fringe. Split the fan at mid-span
    # to keep the end triangles short along each original edge.
    mid = index + ring[-1] + 1
    split = start + (count + 1) // 2
    fan = (i + (index >= split[i])) % len(ring)
    corner = mid[split % len(i)]
    upper = ring - len(ring)
    faces.pop()
    for row, wind in ((upper, 1), (ring, -1)):
        side = np.stack((mid, np.roll(mid, -1), row[fan]), axis=1)
        join = np.stack((corner, np.roll(row, -1), row), axis=1)
        faces.extend((side[:, ::wind], join[:, ::wind]))
    points.append(fringe)
    return mid


def back_return(points, faces, ring, normal):
    """Wrap the rear fleece over the sewn edge into a shallow padded back."""
    lip = points[-2]
    centre = lip.mean(0)
    radial = lip - centre
    # Retain the swept shoulder of the cutout. Ease the gathering
    # into the broad back so a hard fan does not radiate from its centre.
    along = radial @ normal
    tangent = radial - np.outer(along,normal)
    for scale,depth in ((.955,.005),(.62,.013)):
        start = sum(map(len,points))
        row = start + np.arange(len(lip))
        points.append(centre + scale*tangent + np.outer(scale**2*along-depth,normal))
        faces.append(triangles(row,np.roll(row,-1),np.roll(ring,-1),ring))
        ring = row
    tip = sum(map(len,points))
    points.append((centre-.016*normal)[None,:])
    faces.append(np.stack((np.full(len(ring),tip),np.roll(ring,-1),ring),axis=1))


def headrest(part, back, height, frame=BACK, lift=0.):
    """An oval drum with slightly flattened underside and piped end panels."""
    # A single crown is weak evidence for the track stop. Keep the
    # mounting centred on the rails and set the two headrest stems.
    _, up, ahead = frame
    front = back[1] > -.9
    extension = (-.012 if back[0] < 0 else -.046) if front else (.001 if back[0] > 0 else -.036)
    for dx in (-.064, .064):
        base = back + dx * X + (.5 * height - .035) * up
        part("Chrome").bar(base, base + (.097 + extension + lift) * up, .006, 10)
        part("Charcoal").bar(base + .030 * up, base + .041 * up, .011, 12)
    head = back + (.5 * height + .063 + extension + lift) * up
    c, s = circle(40 if front else 28)
    # Squeeze the lower rear quarter against the posts. Small radial gathers
    # die out a few centimetres inboard of the welt.
    flat = np.maximum(s, -.84 + .10 * c)
    section = np.outer(.061 * c - .008 * s, ahead) + np.outer(.069 * flat, up)
    angle = np.arctan2(s, c)
    gather = ((.017 * np.cos(13 * angle + 3 * c) + .012 * np.sin(17 * angle))
              * (.68 - .58 * s))[:, None]
    if front:
        gather *= 0.
        # The welt in 0400 runs along a flattened rear panel, with
        # the forward arc slightly fuller at the shoulder.
        head += .0026 * np.sign(back[0]) * X + .004 * Y - .009 * Z
        face = (.062 if back[0] < 0 else .068) * c - .006 * s
        flat_back = (-.049 if back[0] < 0 else -.055) + .001 * s
        # Blend the two flats with the end arc. The piping and leather
        # follow the same tangent through both transitions.
        rear = .004 * np.logaddexp(face/.004, flat_back/.004)
        sole = .068 * np.logaddexp(s/.068, (-.84 + .10*c)/.068)
        section = np.outer(rear, ahead) + np.outer((.074 if back[0] < 0 else .083) * sole, up)
    profile = [(.128, .10), (.126, .71), (.124, .89), (.120, .95),
               (.115, .98), (.106, 1.), (.073, 1.035), (.039, 1.046)]

    if front:
        # Reserve finer sampling for the visible arc. A single flat
        # end cap and a longer crown course replace two inner hoops.
        profile = profile[1:-2] + [(.064, 1.038)]

    def ring(side, d, scale):
        along = side * d
        if front:
            # Domed ends fall away from the crown, especially noticeable
            # looking down the long axis in 0400.
            fall = (d/.128)**3
            drop = .010 if back[0] < 0 else .016
            return head + along * X + scale * section - drop*fall*Z - .009*fall*Y
        tilt = along * np.sign(back[0]) / .121
        centre = head + along * X + (.004 + .012 * tilt) * Y - .006 * tilt**2 * Z
        if back[0] > 0:
            # The top of the far rest appears almost horizontal in
            # 0400. Its inboard end stands proud of the bolster.
            centre += .008*tilt*Z - .004*X
            centre += .006*tilt*X + .004*Y - .002*Z
            # The crown remains over the two stems. The inboard end
            # slopes back and down over the top of the bolster.
            centre -= max(-tilt, 0.)**2 * (.019*X + .019*Y + .0165*Z)
        else:
            centre -= (.008 * tilt + .004) * Z
            # Compression against the near shoulder flattens the underside.
            centre = centre + np.outer(.013*np.clip(-s/.84, 0., 1.)**2, up)
            # The near rear headrest rounds into the padded shoulder,
            # dropping the inboard end towards the outer seam.
            centre += (-.006*Z - .007*Y)*np.exp(-((along-.085)/.066)**2)
        return centre + (scale + gather * np.exp(-((d - .116) / .026)**2)) * section * [1, 1, 1.44 if back[0] > 0 else 1.29]

    part("PearlHide" if front else "Leather", "Headrests").loft([
        ring(side, d, scale) for side in (-1, 1) for d, scale in profile[::-side]
    ])
    for side in (-1, 1):
        part("Piping").sweep(ring(side, .123 if front else .121, .924 if front else .95), .00195, X, 5 if front else 6, closed=True)


def woven_band(mesh, path, guide, face, offset, width):
    """Keep both sides of a thin woven band on the same diagonal through a twist."""
    delta = np.diff(path, axis=0)
    axis = np.vstack((delta[0], delta[:-1] + delta[1:], delta[-1]))
    normal = unit(np.cross(axis, guide))
    across = unit(np.cross(normal, axis))
    x, y = rounded(width, .0002, 0., 0).T
    loops = (np.asarray(path)[:, None, :]
             + (offset + x)[:, None] * across[:, None, :]
             + (face*.000655 + y)[:, None] * normal[:, None, :])
    rings = np.arange(4 * len(path)).reshape(-1, 4)
    following = np.roll(rings, -1, axis=1)
    quads = np.stack((rings[:-1], following[:-1], following[1:], rings[1:]))
    # A tube sweep splits the underside in the opposite direction.
    # Its hidden triangle can stick through a 0.2 mm band at the guide.
    buried = 2 if face > 0 else 0
    quads[:, :, buried] = np.roll(quads[:, :, buried], -1, axis=0)
    mesh.add(loops, triangles(*quads), (np.sign(y)[:, None]*normal[:, None, :]).reshape(-1, 3))
    mesh.cap(loops[0, ::-1])
    mesh.cap(loops[-1])


def webbing(part, curve, guide, width, finish="Strap", warp=False):
    """Two-faced webbing. The light warp on the front is recessed on the reverse."""
    profile = rounded(width, .0012, .00045, 1)
    if not warp:
        part(finish).sweep(curve, 1., guide, section=profile)
        return
    # The 45 mm shoulder web has the opposite weave on its two sides.
    # Place the colour boundaries on the same generators of the twist
    # as the foundation so the woven bands cannot cut across a fold.
    loom = (np.array([.01125, .00475, -.00475, -.01125]) if finish == "RearBelt"
            else np.array([.012, .004, -.004, -.012]))
    land = np.column_stack((loom, np.full(4, .0006)))
    profile = np.vstack((profile[:2], land, profile[2:6], -land, profile[6:]))
    part(finish).sweep(curve, 1., guide, section=profile)
    if finish == "RearBelt":
        for offset in (-.008, .008):
            stripe = rounded(.007, .00142, .00025, 1) + [offset, 0]
            part("StrapWarp", "StrapWarp/Weave").sweep(curve, 1., guide, section=stripe)
        return
    # 0399 shows two light bands. In 0400 the intervening yarns
    # face the cabin, giving three pale bands with two dark valleys.
    for face, strips in ((-1., [(-.008,.008), (.008,.008)]),
                         (1., [(-.017025,.01005), (0.,.008), (.017025,.01005)])):
        material = "FaceWarp" if face < 0 else "ReverseWarp"
        accent = part(material, material + "/Weave")
        for offset, span in strips:
            woven_band(accent, curve, guide, face, offset, span)


def belt(part, path, finish="Strap", guide=X, width=.038):
    """Form a strap over a padded surface."""
    curve = smooth_curve(path, 21 if len(path) >= 6 else 13, samples_per_seg=24)
    webbing(part, curve, guide, width, finish, finish == "Strap" and guide is X)
    return curve


def shoulder(part, side, station, guide, latch, offset):
    """Lead each web through the opposite slot and tension it to the headrest guide."""
    from upper_trim import plate, slot_axis

    x = -.0285 * side
    start = plate(x, slot_axis(x), 0.) - FLOOR_FRAME
    if side < 0:
        lower = [(-.143, station-.310, .218), (-.162, station-.280, .161),
                 (-.212, station-.226, .065), (-.257, station-.150, -.053),
                 (-.282, station-.131, -.129)]
    else:
        lower = [(.114, station-.346, .198), (.129, station-.308, .157),
                 (.146, station-.275, .119),
                 (.166, station-.238, .072), (.240, station-.187, -.037),
                 (.305, station-.158, -.130)]
    # Turn through the guide onto the shoulder. Avoid a free span
    # between two distant control points as the back is reclined.
    if side > 0:
        lower[0] = guide + [.004, .015, -.034]
        lower[1] = .52*lower[0] + .48*np.array(lower[2])
    contact = smooth_curve([guide, *lower, latch], 16, samples_per_seg=24)
    # Vertical through the plate, then a straight span. Roll away from
    # the slot angle as the two inner selvages pass each other.
    span = np.linspace(start-.018*Z, guide, 9)
    # At independent aft settings each strap bears against the edge of
    # the other web. Break its straight line once at that contact.
    t = np.linspace(0., 1., len(span))
    span[:, 1] -= side*.60*max(0., offset+.013)*np.minimum(t, .84*(1.-t))
    # The spans bear against each other just below the aperture.
    # The pilot web takes the shorter path around the crossing
    # and both continue straight to their respective guides.
    span[:, 0] -= (.008 if side > 0 else .016)*np.minimum(t/.125, (1.-t)/.875)
    # Both free spans bow forward together below the slot.
    if side > 0:
        # With the opposite seat forward the right span bears on
        # the rear edge of the crossing web and bows towards the guide.
        reach = np.clip((-offset-.052)/.17, 0., 1.)
        span[:, 1] -= .0131*reach*np.sin(np.pi*t)**1.48
    span[:, 1] += (.014 if side > 0 else .015)*np.sin(np.pi*t)
    curve = np.vstack((start+.010*Z, start-.007*Z, span[:-1], contact))
    twist = np.r_[.30, .30, .30, .035, .035, np.linspace(.03, 0., 5), np.linspace(0., .58, len(contact))]
    if side > 0:
        # The exposed span turns its broad face towards the rear
        # seat (0400), then flattens as it enters the guide.
        twist[6:10] = [.11+.09*reach, .185, .21, .175]
        twist[10:] = np.linspace(.12, -.24, len(contact))
    else:
        # The lap tongue turns the last few centimetres edge-on.
        twist[-4:] += np.array([.02, .19, .40, .61])
    webbing(part, curve, X-side*twist[:, None]*Y, .045, warp=True)


def reclined(point, station, angle):
    """Rotate the back and post fittings together about the transverse pivot."""
    centre = np.array([0., station-.269, -.245])
    c, s = np.cos(angle), np.sin(angle)
    return centre + (np.asarray(point)-centre) @ np.array([[1,0,0],[0,c,s],[0,-s,c]])


def bench_strap(part, side):
    """Park the loose tongue on the outer roll with its slot beside the fold (0400)."""
    if side > 0:
        path = [(.338,-1.155,.174),(.333,-1.129,.229),(.329,-1.054,.242),
                (.336,-.992,.223),(.328,-.968,.191),(.321,-.951,.153),
                (.319,-.934,.099),(.313,-.924,.036),(.311,-.913,-.009)]
        turn = np.array([.292,-.906,-.043])
        tail = [(.332,-.884,-.085),(.350,-.864,-.135),(.353,-.871,-.182),
                (.350,-.884,-.239)]
        guide = X+.41*Y
    else:
        path = [(-.338,-1.155,.174),(-.351,-1.129,.229),(-.355,-1.054,.235),
                (-.351,-1.008,.220),(-.345,-.979,.187),(-.339,-.960,.145),
                (-.339,-.941,.100),(-.3347,-.932,.060),(-.3277,-.923,.016),
                (-.318,-.912,-.023),(-.312,-.901,-.057)]
        turn = np.array([-.324,-.880,-.118])
        tail = [(-.342,-.866,-.148),(-.374,-.865,-.190),(-.372,-.883,-.243)]
        guide = X-.032*Y

    # Both halves terminate on the same cross pin. Sweep the selvages
    # along with the stepped middle to avoid thin floating stripes.
    upper = smooth_curve([*path, turn], 16)
    lower = smooth_curve([turn, *tail], 7)
    webbing(part, np.vstack((upper[:-1],lower)), guide, .040, "RearBelt", warp=True)
    up = unit(upper[-2]-turn)
    normal = unit(np.cross(up,guide))
    across = np.cross(normal,up)
    axes = (across, normal, up)
    # The web folds over the outer bar. The slotted tip projects
    # towards the centre cushion, following the inclination of the web.
    tongue = turn + .005 * normal
    trim = part("AnodizedBlack")
    trim.box(tongue, (.041,.011,.010), .002, axes=axes)
    tip = tongue - side*.019*across - .016*up
    trim.box(tip, (.006,.008,.029), .002, axes=axes)
    trim.box(tip + side*.017*across, (.007,.008,.029), .002, axes=axes)
    trim.box(tip + side*.008*across-.012*up, (.017,.008,.006), .002, axes=axes)
    # Double the end back onto the web from the pin and stitch it down.
    fold = upper[-3:]+np.outer([.0015,.002,.006],normal)
    part("RearBelt").sweep(fold, 1., across, section=rounded(.037,.0012,.0004,1))
    for delta in (-.003, .003):
        p = fold[0]+.0006*normal+delta*up
        part("Piping").bar(p-.019*across, p+.019*across, .0008, 6)


def skirt_return(part, station):
    """Loose end of the pilot cover below the door-side bolster in 0399."""
    # The skirt is tucked under the side of the foam. Keep the turned
    # edge clear of the back pocket and outside the rear cushion.
    loops = []
    for z, aft, width in ((-.379,.413,.041),(-.366,.418,.060),(-.302,.412,.080),
                          (-.259,.405,.091),(-.218,.408,.099),(-.170,.415,.104)):
        loops.append([(-.427+dx, station-aft+(width+.126)*t, z) for t,dx in
                      ((0.,0.),(.08,-.013),(.34,-.017),(.55,-.012),
                       (.79,-.016),(1.,-.007),(.86,.009),(.18,.010))])
    part("Sheepskin").loft(loops[::-1])


def seat_pocket(part, side, station, angle):
    """Fit the bound leather pocket to the back of the moving cover."""
    # Sample the actual back rather than extrapolating the shoulder slope
    # over the gathered skirt. Work in the reclined seat frame.
    skin = part("Sheepskin")
    vertices = skin.points[-1]
    tri = skin.faces[-1] - (skin.count-len(vertices))
    p = reclined(np.array([side*.225, station-.304, .001]), station, angle)
    up = np.cos(angle)*UP - np.sin(angle)*AHEAD
    rear = np.cross(X, up)
    basis = np.array([X, up, rear])
    a, b, c = ((vertices-p) @ basis.T)[tri].transpose(1, 0, 2)
    b, c = b-a, c-a
    det = b[:,0]*c[:,1]-b[:,1]*c[:,0]
    valid = np.abs(det) > 1.e-10
    a, b, c, det = (v[valid] for v in (a, b, c, det))

    def outside(u, v):
        x, z = u-a[:,0], v-a[:,1]
        s = (x*c[:,1]-z*c[:,0])/det
        t = (z*b[:,0]-x*b[:,1])/det
        hits = (s >= 0) & (t >= 0) & (s+t <= 1)
        return np.max((a[:,2] + s*b[:,2] + t*c[:,2])[hits])

    # IPC 25-10, item 75G. Position and access through the slipcover
    # are inferred. Leave an open mouth with a rolled binding.
    loops, lip = [], []
    for u in np.linspace(-.131, .131, 7):
        slack = 1-(u/.131)**2
        row = []
        for v, depth in ((-.184,0.), (-.13,.007), (-.053,.014), (-.049,.014)):
            q = p + u*X + v*up + (outside(u,v)+.009+slack*depth)*rear
            row.append(q)
        lip.append(q)
        loops.append(row + [q-.011*rear for q in reversed(row)])
    part("Leather", "SeatbackPockets").brow(loops[::-1])
    part("WindowTaupe", "PocketRoll").sweep(lip, .004, up, 6)


def restraints(part, side, front, station, offset=0., angle=0., lift=0.):
    """Fit the sliding front harness or the fixed rear lap and shoulder hardware."""
    if front:
        seat_pocket(part, side, station, angle)
        if side < 0:
            skirt_return(part, station)
        port = side < 0
        # The ring hangs from a short swinging arm at the inboard post.
        drop = np.clip(-lift/.008, 0., 1.)
        guide = np.array([-.130, station-.340, .269] if port else
                         [.110, station-.350+.004*drop, .229-.025*drop])
        guide = reclined(guide + lift*UP, station, angle)
        latch = np.array([-.316, station-.108, -.176] if port else [.367, station-.119, -.192])
        shoulder(part, side, station, guide, latch, offset)
        # The rounded guide returns to a collar on the inboard headrest post.
        u, v = circle(24)
        across = X + (-.14 if port else .49)*Z
        along = Y + (.36 if port else .29)*Z
        hoop = guide + np.outer(.041*u, across) + np.outer(.032*v, along)
        # Locate the collar on the same inner tube as the headrest.
        base = np.array([-.208 if port else .2054, station-(.347 if port else .370), .001])
        stem = reclined(base + (.276+lift-.023*drop)*UP, station, angle)
        # In the lowered setting the return swings round the inboard
        # shoulder before bending back to the stem.
        elbow = stem if port else stem - drop*(.092*X+.050*Y+.055*Z)
        trim = part("WebGuideBeige", "WindowTaupe")
        trim.sweep(hoop, 1., Z, closed=True, section=rounded(.017, .011, .003, 1))
        if np.linalg.norm(elbow-stem) > .001:
            trim.bar(elbow, stem, .007, 8)
        # The two legs meet at the rear tangent as the ring swings down.
        heel = guide-.032*along
        neck = guide + side*.041*across
        trim.bar(neck, (1.-drop)*elbow + drop*heel, .007, 8)
        trim.bar(heel, elbow-.006*UP, .006, 8)
        trim.bar(stem-.006*UP, stem+.006*UP, .014, 12)
        # Take up the slack across the crown of the pilot cushion.
        # Opposite, the loose lap web lies in the angle of the back.
        crown = (-.178, station-.084, -.180) if port else (.175, station-.139, -.204)
        lap = belt(part, [(side*.045, station-.157, -.238),
                          (side*.068, station-.128, -.210), crown, latch], "Strap", Y, .044)
        axis = unit(side*1.04*X-Z-.10*Y)
        flat = unit(np.cross(axis, Y+1.12*side*X))
        normal = np.cross(flat, axis)
        buckle = latch+.056*axis
        # Turn the anchored end flat over the side of the pilot pad.
        if port:
            tail = [(-.392, station-.108, -.206), (-.445, station-.103, -.215),
                    (-.461, station-.101, -.315)]
        else:
            tail = [buckle+.035*axis, (.423, station-.134, -.231),
                    (.447, station-.110, -.315)]
        belt(part, [buckle, *tail, (side*.447, station-.135, -.374),
                    (side*.427, station-.145, -.420)], "Webbing", Y if port else flat, .044)
        axes = (normal, flat, axis)
        part("AnodizedBlack").box(buckle, (.026, .048, .061), .006, 3, axes, .003)
        part("Red").box(buckle+.013*normal-.023*axis, (.005, .032, .011), .002, 2, axes)
        metal = part("Brushed")
        metal.box(latch+.018*axis, (.009, .035, .024), .002, 2, axes)
        for sign in (-1, 1):
            end = latch+sign*.024*flat
            metal.bar(end-.009*axis, end+.014*axis, .0035, 8)
        metal.bar(latch-.024*flat, latch+.024*flat, .0035, 8)
        # Rolled tongue ends and the keeper on the returned lap web.
        for sign in (-1, 1):
            end = latch + sign*.020*flat + .011*axis
            metal.bar(end-.002*normal, end+.003*normal, .006, 10)
        along = unit(lap[-2]-lap[-4])
        face = unit(np.cross(along, Y))
        part("Brushed").box(lap[-3], (.004,.046,.004), .001, 1,
                            (along, np.cross(face, along), face))
    else:
        bench_strap(part, side)


def support(part, x, station):
    """Slotted tracks, sliding feet and seat adjustment handle (0418)."""
    side = np.sign(x)
    front = station + (.132 if side < 0 else .138)
    for dx in (.1275, .4147):
        # Hole centres at the top of the raised flanges, 0418 and 0419.
        if dx < .2:
            rise = .0010 if side < 0 else .0015
        else:
            rise = .0084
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
        for _ in range(12):
            u, v = rng.uniform([-.006, -.375], [.006, .295])
            a = p + .87 * u * X + v * Y + .01254 * Z
            finish = "Alloy" if u > 0 else "Brushed"
            part(finish, "WearLines" if u > 0 else "Polish").bar(
                a, a + rng.uniform(.009, .078) * Y, .00015, 5)
        if dx < .2:
            for y in np.linspace(-.345, .345, 27):
                c = p + y * Y + .005 * Z - side * .0104 * X
                # Preserve the structural drill stations at the installed
                # flange height. The truck bolts above move with the seat.
                y_fs = survey_y(c[1] + FLOOR_FRAME[1], c[2] + FLOOR_FRAME[2])
                c[1] = y_fs - FLOOR_FRAME[1]
                part("Scuffed", "TrackHoles").bar(c, c + .00035 * Z, .00235, 8)
        for y in (station - .097, front):
            # Passenger roller centre sits 41 mm behind the pilot-side
            # offset on its mounting plate. Keep the carriage over the slot.
            passenger = side > 0 and dx < .2
            c = np.array([side * (dx + .002 if passenger else dx + .004),
                          y - (.041 if side > 0 else 0.), -.559 + rise])
            part("Scuffed").box(c, (.027, .056, .019), .004, 3, bevel=.002)
            # Broad flat sides visible where the frame meets the track in 0419.
            part("BluedSteel").sweep([c, c + .146 * Z - .048 * Y], 1., X,
                                     section=rounded(.025, .038, .004, 2))
            # Recessed roller and shouldered bolt between the two ears.
            # The bright outer boss is visible below the damper in 0418.
            hub = c + .002 * Z
            for sign in (-1, 1):
                cheek = hub + sign * .012 * X
                part("BluedSteel", "FootEars").box(cheek, (.003, .041, .024), .001)
                part("Brushed", "FootBolts").bar(cheek, cheek + sign * .005 * X, .0065, 10)
            part("Brushed").bar(hub - .017 * X, hub + .017 * X, .0035, 8)
    # The cross rod sits just above the rollers. Follow its bent release wire
    # up to the middle of the spool-shaped grip in 0418.
    if side > 0:
        front -= .041
    rod = np.array([side * .2711, front, -.541])
    part("Alloy").bar(rod - .145 * X, rod + .145 * X, .004)
    for sign in (-1, 1):
        part("Retainer").bar(rod + sign * .128 * X, rod + sign * .061 * X, .006)
    handle = np.array([side * .294, front - .018, -.485])
    part("Brushed").box(handle - .011 * Y + .042 * Z, (.011, .004, .087), .001, 2,
                        (X, unit(Y + .262 * Z), unit(Z - .262 * Y)))
    part("BlackGloss").revolve(handle, unit(X + .045 * Y - .16 * Z), [(-.043, .015), (-.040, .016),
        (-.027, .010), (-.020, .009), (.020, .009), (.027, .010), (.040, .016), (.043, .015)])
    part("Alloy").bar(handle - .005 * X, handle + .005 * X, .0105)
    for offset in (.061, -.044):
        part("BluedSteel").bar(rod + side * offset * X, handle + .14 * offset * X, .0025, 8)
    if side < 0:
        # Inboard crank on the pilot side only. The other foot has a cable loop.
        pivot = np.array([-.151, front - .009, -.520])
        # The arm first comes straight off the axle. The second bend
        # follows the inner rail and ends with a short cylindrical grip.
        arm = smooth_curve([pivot, pivot + .048 * Y - .002 * X - .006 * Z,
                            pivot + .061 * Y - .009 * X - .009 * Z,
                            pivot + .101 * Y - .049 * X - .006 * Z,
                            pivot + .112 * Y - .053 * X - .004 * Z,
                            pivot + .132 * Y - .050 * X], 28)
        part("BlackGloss").sweep(arm, 1., Z, section=rounded(.021, .016, .005, 3))
        part("BluedSteel").bar(pivot - .012 * X, pivot + .026 * X, .011)
        part("Retainer").bar(arm[-1] - .016 * Y, arm[-1]+.018*Y, .012)
        part("Brushed").bar(arm[-1]+.017*Y, arm[-1]+.020*Y, .010)
        part("Alloy").revolve(arm[-1]+.020*Y, Y, [(-.003, .0121), (.001, .0121),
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
    # Recess the stamped pan under the rolled apron, including the
    # inboard turn visible either side of the extinguisher in 0419.
    part("Scuffed").box((side*.254, station-.012, -.394), (.362, .377, .029), .010, 4, bevel=.005)


def ferrule(mesh, start, end, radius, n=6):
    """Tube with shared rims where both ends seat in adjacent fittings."""
    u, v, _ = tube_frame(np.subtract(end, start))
    a, b = circle(n)
    rim = radius*(np.outer(a,u)+np.outer(b,v))
    i = np.arange(n)
    j = np.roll(i, -1)
    mesh.add(np.vstack((start+rim, end+rim, start, end)),
             np.vstack((triangles(i,j,j+n,i+n), np.column_stack((i*0+2*n,j,i)),
                        np.column_stack((i*0+2*n+1,i+n,j+n)))))


def bench_frame(part):
    """Open rear seat frame with three front and two aft mounts (MM 25-10)."""
    frame = part("FramePaint", "BenchTubes")
    shoes = part("Scuffed", "BenchFeet")
    bolts = part("Brushed", "FootPins")
    for y, offsets in ((-.656, (-.305, 0., .305)), (-.938, (-.305, .305))):
        ferrule(frame, (-.37,y,-.395), (.37,y,-.395), .012, 7)
        for x in offsets:
            foot = np.array([x, y, carpet(y)-FLOOR-.536])
            shoes.box(foot+.003*Z, (.034,.006,.055), axes=(X,Z,-Y), seated=True)
            ferrule(frame, foot+.005*Z, (x,y,-.395), .012, 6)
            pin = foot+.019*Y
            ferrule(bolts, pin+.005*Z, pin+.010*Z, .005, 6)
            if x:
                high = np.array([x,-.797,-.395])
                ferrule(frame, foot+.013*Z, high, .007, 6)
                if y < -.8:
                    ferrule(frame, (x,y,-.395), (x,-.656,-.395), .010, 6)
    # Release shaft along the front tube, with the lever bent forward.
    ferrule(bolts, (-.309,-.662,-.412), (.309,-.662,-.412), .005, 6)
    frame.sweep([(-.15,-.662,-.412),(-.15,-.591,-.428),(-.205,-.591,-.428)],
                .005, Z, 6)


def seat_pair(assembly, front, pilot_advance=0., passenger_advance=0.,
              passenger_recline=0., passenger_lift=0.):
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
        crease = part("SeatFold")
        cushion(part("Leather"), np.array([0, y, -.324]), .830, .374, .141, crease=crease)
        cushion(part("Leather"), np.array([0, -1.054, -.020]), .825, height, .139, back=True, crease=crease)
        # Soft rear apron visible between the two split pads.
        part("Leather").box((0, -.992, -.311), (.800, .148, .102), .032, 4, bevel=.014)
        bench_frame(part)
    for side in (-1, 1):
        if front:
            # Each carriage moves independently from its neutral station.
            y = -.186 + pilot_advance if side < 0 else -.161 + passenger_advance
        x = side * (.225 if front else .168)
        back = np.array([x, y - .304, .001] if front else [x, -1.054, -.020])
        angle = np.radians(passenger_recline) if front and side > 0 else 0.
        lift = passenger_lift if front and side > 0 else 0.
        up = np.cos(angle)*UP - np.sin(angle)*AHEAD
        frame = (-X, up, np.cross(up, X))
        if front:
            back = reclined(back, y, angle)
            support(part, x, y)
            cushion(part("Sheepskin"), back, .419, height, .122, back=True, fleece=True,
                    frame=frame)
            cushion(part("SeatPile"), np.array([side*.254, y, -.330]), .405, .479, .171,
                    fleece=True)
        stem = back.copy()
        if front:
            stem[0] = -.272 if side < 0 else .2694
            stem -= (.043 if side < 0 else .066) * (np.cos(angle)*Y + np.sin(angle)*Z)
        else:
            stem[0] = .240 if side > 0 else -.176
            stem[1] += .010 if side > 0 else .052
        headrest(part, stem, height, frame, lift)
        # The near guide is higher. As both seats travel aft it takes
        # up longitudinal slack sooner than the other guide.
        offset = passenger_advance - pilot_advance - .16*min(0., passenger_advance)
        restraints(part, side, front, y, offset, angle, lift)


# Same fibre on the pan, back and turned edges. The shader varies only
# the light return with lay and compression. Neutral references are the
# jamb and headrest in 0399 and the exposed tracks in 0418 and 0419.
HIDE = (.308, .292, .276)
WARP = ((.236, .226, .216), 0., .66)
WOOL = ((.374, .352, .359), 0., .92)
FINISHES.update({
    # Light returning from between two facing hides including the first bounce.
    "SeatFold": (tuple(c*(.37+.63*c) for c in HIDE), 0., .65),
    "PearlHide": (HIDE, 0., .44),
    "Strap": ((.306, .285, .266), 0., .76),
    "FaceWarp": WARP,
    "ReverseWarp": WARP,
    "RearBelt": ((.568, .531, .493), 0., .65),
    "LapWeb": ((.134, .126, .127), 0., .86),
    "Sheepskin": WOOL,
    "SeatPile": WOOL,
    "WebGuideBeige": ((.265, .222, .180), 0., .33),
})
# Common stock on both rows. The front headrests retain their softer finish.
CABIN_COLOURS.update({
    ("Leather", "Leather"): HIDE,
    ("Leather", "Headrests"): HIDE,
})
# Small hides with a broad, soft highlight at the gathered welts.
FINISHES["Leather"] = (FINISHES["Leather"][0], 0., .382)
RELIEF["Leather"] = ("leather", .0038)
for web in ("FaceWarp", "ReverseWarp", "Strap", "StrapWarp", "RearBelt", "LapWeb", "Webbing"):
    RELIEF[web] = ("webbing", .00124)

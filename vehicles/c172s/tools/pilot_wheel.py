"""Pilot casting, thumb switches and centre pressing measured on N642SP.

Datums in mm from the column centre with the column at neutral. The two
horns differ. The switch heads in 0393 and 0420 and the profile in 1831
constrain the inboard return. 1834 looks along the outboard return.
"""

import numpy as np

from skin_mesh import patch
from surfaces import X, Y, Z, rounded, unit


# Stations along the U. Distance out from the hub and height on each
# edge, forward station, thickness fore and aft and corner radius. Use
# separate rails through the tight bend to avoid a fold on the inside.
LEFT = (
    (24, -66.1, 24, -3.5, -30.2, 44.9, 5.0),
    (45, -66.2, 45, -15.6, -29., 40.1, 6.0),
    (85, -63., 85, -25.3, -27.5, 37.6, 6.0),
    (122., -54.5, 116.5, -28., -24.4, 34.6, 6.0),
    (138.1, -50.9, 120.5, -27.8, -23.8, 32.4, 6.0),
    (145.9, -45.5, 123.7, -27.1, -25.6, 31., 6.0),
    (150.3, -35.3, 124., -24.2, -28.7, 30.1, 7.0),
    (147.9, -14., 119.2, -14.3, -30.7, 29.1, 7.0),
    (136.5, 14.1, 108.5, 9.9, -28.6, 30.5, 8.0),
    (126., 37.2, 99.7, 29.8, -24.9, 31.8, 8.0),
    (121.0, 48.3, 94., 38., -23.3, 34.5, 8.2),
)
RIGHT = (
    (24, -66.1, 24, -3.5, -30.2, 44.9, 5.0),
    (45, -63.5, 45, -15.5, -31.6, 42.5, 6.0),
    (85, -56.2, 85, -23.4, -30.7, 41.7, 6.0),
    (125.1, -48.9, 118.6, -27.5, -28.7, 39.5, 6.0),
    (139.9, -46.9, 122., -27.65, -28.2, 37., 6.0),
    (145., -44.1, 124.4, -27.1, -28.2, 35.3, 6.0),
    (146.2, -35., 124.7, -24.9, -28.2, 33.8, 7.0),
    (143.6, -13.6, 121.3, -14.8, -27.5, 31.5, 7.0),
    (135.2, 15.4, 113., 9.3, -25.3, 31.9, 8.0),
    (126.4, 37.7, 104.9, 28.3, -23.1, 31.9, 8.0),
    (123.3, 48.8, 99.8, 39.2, -24.2, 33.1, 8.0),
)


def head(hand):
    """Right, forward and outward directions of the inclined cap on each horn."""
    if hand < 0:
        position = np.array([-95.1, -23.1, 83.3])
        right = unit(np.array([.9265, -.1777, -.3317]))
        along = np.array([.32, .787, .523])
    else:
        position = np.array([98.6, -24.2, 83.1])
        right = unit(np.array([.9311, .029, .3635]))
        along = np.array([-.2087, .8609, .4639])
    up = unit(np.cross(right, along))
    return position, right, np.cross(up, right), up


def section(hand, section):
    """Round the cross section between opposite edge stations."""
    x, z, a, b, y, depth, radius = section
    span = np.array([a-x, 0., hand*(b-z)])
    center = np.array([hand*(x+a)/2, y, (z+b)/2])
    u, v = rounded(depth, np.linalg.norm(span), radius, 6).T
    return center + np.outer(u, Y) + np.outer(v, unit(span))


def shoulder(hand):
    """Blend the thumb shelf and the leaning switch plane into one casting."""
    c, right, along, normal = head(hand)
    # Roll the fore-aft tangent up to the plane of the switch. The
    # inboard rim turns under the palm before joining the plate.
    for x, z, a, b, y, depth, r, roll in (
        (119, 56, 87, 42, -22., 36., 8.6, .12),
        (116, 63, 77, 44, -21., 38., 10., .26),
        (114, 69, 70, 49, -20., 40., 12., .41),
        (113, 76, 68, 56, -20., 41., 13., .58),
        (112, 82, 71, 63, -21., 41., 11., .74),
    ):
        if hand > 0:
            x += 3
            a += 5
        else:
            b += 3.7 * min(1., (68-b)/12.)
            x += 1.5
        tangent = unit((1-roll)*Y + roll*along)
        span = np.array([a-x, -right[1]*(x-a)*roll, hand*(b-z)])
        width = np.linalg.norm(span)
        u,v = rounded(depth, width, r, 6).T
        at = np.array([hand*(x+a)/2, y, (z+b)/2])
        yield at + np.outer(u, tangent) + np.outer(v, unit(span))
    for offset, width, depth, radius in ((-5., 35., 42., 8.), (-1.5, 32., 41., 6.),
                                         (-.4, 31.5, 40.5, 6.), (0., 30., 39., 5.2)):
        u, v = rounded(depth, width, radius, 6).T
        yield c + offset*normal + np.outer(u, along) - np.outer(v, right)


def horn(hand):
    """Sections from the boss out to the left trim switch or right cover plate."""
    rail = LEFT if hand < 0 else RIGHT
    loops = np.array([*(section(hand, row) for row in rail), *shoulder(hand)])
    # Fair the aft edge into the cap. The outside corner of the left
    # housing turns back sharply, just before the rolled landing.
    for _ in range(2):
        loops[12:17] = .25*loops[11:16] + .5*loops[12:17] + .25*loops[13:18]
    if hand > 0:
        palm(loops)
        heel(loops)
    return loops


def palm(loops):
    """Shallow, compound radius down the aft outside of the right grip.

    A circular corner pinches the specular band of 1831 into a fine line.
    Preserve both tangents and the extreme width as the casting turns
    under the thumb rest. Distances along the station rails are in mm.
    """
    rows = loops[6:15]
    end = rows[:, 20] - rows[:, 14]
    across = unit(rows[:, 14] - rows[:, 13])
    fore = unit(rows[:, 21] - rows[:, 20])
    # The last four planes are oblique. Resolve in the two tangents.
    spread = np.sum(np.cross(end, fore) * unit(np.cross(across, fore)), axis=1)
    width = spread / np.linalg.norm(np.cross(across, fore), axis=1)
    roll = width[:, None] * across
    t = np.array([0., .206, .447, .68, .866, .969, 1.])
    u = np.array([0., .060, .154, .262, .379, .58, .90])
    rows[:, 14:21] = (rows[:, 14:15] + t[:, None] * roll[:, None]
                      + u[:, None] * (end - roll)[:, None])
    shifts = (-2.27, -.46, .32, .88, 2.48, 2.08, .93, .14, -.03)
    rows[:, 10:21, 1] += np.outer(shifts, (.08, .23, .42, .68, 1., 1., 1., 1., 1., 1., 1.))


def heel(loops):
    """Carry the shallow bevel round the heel, fading it into the lower rail.

    Fore-aft offsets along five generators on the aft face, in mm.
    The change in reflected direction in 1831 constrains the slope
    much more closely than the silhouette alone.
    """
    depth = (
        (-.48, -.61, -.85, -.78, -.71),
        (-1.97, -1.98, -3.08, -1.83, -2.25),
        (-2.32, -1.53, -2.51, -1.68, -2.25),
        (-2.02, -1.47, -1.21, -1.45, -2.25),
        (-1.41, -.98, -.68, -1.02, -.67),
        (-.28, .09, 2.23, 1.94, 1.99),
        (-.43, -.43, -.17, .84, 1.11),
    )
    for row, offsets in enumerate(depth, 1):
        end = 18 if row < 6 else 21
        knots = [8, 11, 12, 13, 14, 16, end]
        loops[row, :, 1] += np.interp(np.arange(loops.shape[1]), knots, [0., *offsets, 0.])


def casting(wheel, center):
    """Smooth the knuckles without rounding over the two seating faces."""
    loops = np.concatenate((horn(-1)[::-1, ::-1], horn(1)))
    near = .75*loops[:-1] + .25*loops[1:]
    far = .25*loops[:-1] + .75*loops[1:]
    sweep = np.stack((near, far), axis=1).reshape(-1, *loops.shape[1:])
    wheel.loft(center + .001*np.concatenate((loops[:1], sweep, loops[-1:])))


def pad_outline():
    """Six flats on the rolled face. The lower ridge is to the right of the shaft."""
    corners = np.array([(23.6, 66.), (-20.4, 66.), (-27.2, -17.7),
                        (-15.8, -42.2), (18.6, -42.2), (30.6, -17.7)])
    before = unit(np.roll(corners, 1, axis=0) - corners)
    after = unit(np.roll(corners, -1, axis=0) - corners)
    t = np.linspace(0., 1., 4)[None, :, None]
    rim = corners[:, None] + 10.5*((1.-t)**2*before[:, None] + t*t*after[:, None])
    tangent = unit(t*after[:, None] - (1.-t)*before[:, None])
    normal = np.column_stack([tangent[:, :, 1].ravel(), -tangent[:, :, 0].ravel()])
    # Stations along the two tall flats let the disconnect bracket
    # land on the side of the hub, without tugging at either corner.
    points = np.roll(rim.reshape(-1, 2), 1, axis=0)
    vectors = np.roll(normal, 1, axis=0)
    for i in (21, 9):
        t = np.array([.28, .60, .85])[:, None]
        points = np.insert(points, i, points[i-1] + t*(points[i]-points[i-1]), axis=0)
        vectors = np.insert(vectors, i, vectors[i]*np.ones_like(t), axis=0)
    return points, vectors


def pad(group, wheel, center):
    """Leather face with a long crown return over a separate painted casting."""
    rim, normal = pad_outline()
    crown = np.clip((rim[:, 1]-37.)/27., 0., 1.)
    cover = []
    for d, width in ((11., 3.), (8., 3.4), (4., 3.2), (2., 2.76),
                     (1., 1.96), (.39, 1.), (.06, .02), (0., -1.46)):
        x, z = (rim + width*normal).T
        y = -67.75 + .17875*z + d
        z = z + crown*1.2*min(d/5., 1.)
        y += crown*max(d-4., 0.)*2.9
        cover.append(np.column_stack([x, y, z]))
    skin = group("HubLeather")
    fold = center + .001*np.stack(cover)
    skin.loft(fold, caps=False)
    skin.cap(fold[0, ::-1])
    # Only the far end is capped. Keep the four holes in the near
    # end open all the way to their pressed-in floors.
    patch(skin, fold[-1], pressing(skin, center), axes=(0, 2), chart_scale=20.)
    # The left shoulder carries the disconnect bracket. Finish in
    # a rolled enamel edge just under the leather, visible in 1831.
    shell = []
    for i, (scale, width) in enumerate(((.50, 0.), (.81, 0.), (1., 2.),
                                       (1., 4.), (1., 4.64), (1., 2.97))):
        x, z = (scale*rim + width*normal).T
        support = np.clip(-x/24., 0., 1.)*np.clip((50.-np.abs(z-4.))/26., 0., 1.)
        x -= (0., 4., 16., 11., 1.6, 0.)[i]*support
        z += (0., 0., 1.3, 2., 1.6, .9)[i]*crown
        edge = -67.75 + .17875*z + crown*20.3
        level = (np.full_like(x, 29.), 12.+.04*(z-60.),
                 .48*edge+3.5, .70*edge+1., .94*edge+9.5, edge+9.7)[i]
        shell.append(np.column_stack([x, level, z]))
    wheel.loft(center + .001*np.stack(shell))


def pressing(stamp, hub):
    """Drawn-in leather mark. The lit wall is left in 1831 and below in 0420."""
    up = unit(Z + .17875*Y)
    aft = np.cross(X, up)
    origin = hub + .001*(1.7*X - (67.75 + .17875*13.6)*Y - 13.6*Z)
    # The top and right recesses are longer. Return exactly the same
    # points to the chart cutter to close the outer sheet at each lip.
    profiles = (
        [(-10, 3.8), (2.5, 3.8), (8.5, 9.8), (-10, 9.8)],
        [(-10, -4), (-5.8, -4), (-.1, 1.6), (-10, 1.6)],
        [(-3.9,-10), (1.8,-10), (1.8,-.3), (-3.9,-6)],
        [(4.,-10), (10.,-10), (10.,8.), (4.,2.)],
    )
    cuts = []
    for profile in profiles:
        poly = np.array(profile)
        tangent = unit(np.roll(poly, -1, 0)-poly)
        normal = tangent[:, ::-1]*[-1, 1]
        miter = normal + np.roll(normal, 1, 0)
        inset = miter/(miter*normal).sum(1, keepdims=True)
        rings = []
        for depth, trim in ((0., 0.), (.16, .44), (.94, 1.27), (1.17, 1.71)):
            corners = poly + trim*inset
            curve = [corners + .048*((1-t)**2*(np.roll(corners, 1, 0)-corners)
                                    + t*t*(np.roll(corners,-1,0)-corners)) for t in (0.,.5,1.)]
            u, v = np.stack(curve, 1).reshape(-1, 2).T
            rings.append(origin + .001*(-depth*aft + np.outer(u, X) + np.outer(v, up)))
        cuts.append(rings[0])
        stamp.loft(rings, caps=False)
        stamp.cap(rings[-1])
    return cuts


def sockets(group, center, right, along, up):
    """Black oxide surround with a pair of counterbored retaining screws."""
    base = group("WheelEnamel", "RockerBase")
    base.box(center, (.0284, .0036, .0365), .0051, 5, (right, -up, along), .00072)
    deck = group("BlackGloss", "TrimSocket")
    deck.revolve(center, up, [(.0014,.0131), (.0027,.0133), (.0032,.0130),
                              (.0035,.0127), (.0058,.0127), (.0064,.01345),
                              (.0068,.01345), (.007,.0131), (.007,.0125),
                              (.0068,.01225)], 40)
    collar = group("SocketSteel", "TrimRing")
    collar.revolve(center, up, [(.00617,.01324), (.00627,.01362), (.00655,.01364),
                                (.00683,.01345), (.00672,.01324)], 36, True)
    center = center + .0036*up
    # Pocketed steel heads sit above the recess.
    steel = group("SocketSteel", "TrimScrews")
    for sign in (-1, 1):
        at = center + (.00047 + sign*.01019)*along
        deck.revolve(at, up, [(.003,.00212), (.0039,.00212), (.0042,.00195),
                              (.0042,.00172), (.003,.00169)], 20, True)
        steel.revolve(at, up, [(.00325,.00158), (.00432,.00158), (.00462,.00129)], 20)
        cross = at + .00464*up
        for axis in (right, along):
            frame = (axis, -up, np.cross(up, axis))
            deck.box(cross, (.0021,.00011,.00042), axes=frame)


def lettering(group, front, right, along, up):
    """The small white —TR IM— stencil is split at the seam between the paddles."""
    ink = group("BandInk", "PaddleInk")

    def stroke(x0, y0, x1, y1, thickness=.68):
        direction = (x1-x0)*right + (y1-y0)*along
        length = np.linalg.norm(direction)
        middle = front + .0005*((x0+x1)*right + (y0+y1)*along)
        ink.box(middle, (.001*length, .00010, .001*thickness),
                axes=(unit(direction), -up, np.cross(up, unit(direction))))

    for sign in (-1,1):
        stroke(sign*7.45, 0., sign*10.45, 0., .84)
    stroke(-6.8, 1.85, -3.9, 1.85)
    stroke(-5.35, 1.82, -5.35, -2.16)
    stroke(-3.04, 2.14, -3.04, -2.16)
    stroke(-3.08, 1.85, -1.25, 1.85)
    stroke(-1.38, 1.9, -.68, 1.27)
    stroke(-.75, 1.39, -.75, .62)
    stroke(-.68, .78, -1.42, .05)
    stroke(-1.29, .15, -3., .15)
    stroke(-2., .22, -.59, -2.02)
    stroke(1.4, 2.15, 1.4, -2.16, .82)
    stroke(2.9, -2.15, 2.9, 2.16)
    stroke(3., 2.06, 4.7, -.77)
    stroke(4.57, -.73, 6.2, 2.05)
    stroke(6.3, 2.16, 6.3, -2.15)


def trim(group, center):
    """Inclined saddle, round switch body and two halves of the sprung rocker."""
    pos, right, along, up = head(-1)
    center = center + .001*pos
    sockets(group, center, right, along, up)
    rubber = group("HardRubber")
    key = group("TrimKnob", "Charcoal")
    seat = center + .00797*up
    axes = (right, -up, along)
    for sign in (-1,1):
        at = seat + sign*.00568*right
        rubber.box(at, (.0096,.0039,.008), .00175, 3, axes, .00047)
        # Brown body and the thin silk-screened top are separate.
        # At full roll the rear skirt occludes the opposite half of
        # a box that includes the whole depth of the switch.
        rubber.box(at + .00333*up, (.01108,.00592,.0099), .00155, 4, axes, .00052)
        key.box(at + .00640*up, (.0105,.00030,.00933), .00132, 4, axes, .00008)
    lettering(group, seat + .0066*up, right, along, up)


def cover(group, center):
    """Blank plate and the short cross edge at the top of the opposite horn."""
    pos, right, along, up = head(1)
    center = center + .001*pos
    axes = (right,-up,along)
    part = group("BlackGloss", "CapSeat")
    part.box(center, (.025, .004, .0375), .0048, 4, axes, .00085)
    cover = group("SwitchHead", "CapPlates")
    cover.box(center + .00202*up, (.022, .002, .0356), .0036, 4, axes, .00057)
    lip = center + .018*along - .00495*up
    part.box(lip, (.023, .011, .0045), .0017, 3, axes, .0006)
    at = lip - .0076*right - .0008*up
    group("SocketSteel", "CapFastener").bar(at, at + .0025*along, .00125, 12)


def disconnect(assembly, group, center, joints):
    """Return of the yellow tab, label and stepped push button seen in 1834."""
    tab = center - .054*X - .026*Y + .0035*Z
    rim = [(-18,-25), (6,-16), (9,-14), (10,-11), (14,21), (13,23),
           (-6,22), (-8,21.5), (-9.7,20), (-10.8,17)]
    group("AnodizedTab", "Bracket").loft([
        [tab + .001*(u*X+y*Y+v*Z) for u,v in rim] for y in (1.4,-1.4)])
    button = tab + .0129*Z + .003*X
    sleeve = group("RimNickel", "DisconnectCollar")
    sleeve.revolve(button, -Y, [(-.001,.00692), (.0017,.00692), (.0021,.00654),
                                 (.0021,.00593), (.00664,.00593), (.007,.00557),
                                 (.007,.00514), (-.001,.00514)], 28, True)
    group("Disconnect", "Red").revolve(button, -Y, [
        (.003,.00491), (.0079,.00491), (.0082,.00476), (.0083,.00465),
        (.00855,.00465), (.00875,.00476), (.00953,.00468), (.00997,.00421)], 24)
    label = "Cabin/Controls/Pilot/DisconnectLabel"
    assembly.display(label, tab + .0009*X - .00162*Y - .00195*Z,
                     .0146, .012, "A/P\nDISC")
    assembly.metadata[label] = "HardRubber", "display_surface", joints, "A/P\nDISC"

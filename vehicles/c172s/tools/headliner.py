"""Moulded ceiling, overhead fittings and suspended acrylic visors (0399, 0400, 0403–0405)."""

import numpy as np
from surfaces import X, Y, Z, retaining_screw, rounded, unit

# Heights inside the existing cabin skin. The centre spine and anchor
# follow the forward slope. Taper down above the rear quarter windows.
STATIONS = np.array([
    (-1.205, .490, .423), (-1.060, .543, .450), (-.912, .593, .477),
    (-.756, .627, .494), (-.440, .665, .506), (.102, .730, .506),
    (.274, .748, .496), (.344, .746, .472),
])


# Forward roof survey in mm. Each row gives Y followed by upper Z
# at the lateral stations. The return must fit under the wing fillet
# even where the top of the moulding is invisible from inside.
ROOF_X = .001 * np.array([0, 180, 320, 375, 420, 450, 470, 490, 505, 515, 525, 532])
ROOF = .001 * np.array([
    (-420, 766, 759, 742, 730, 715, 699, 684, 664, 644, 628, 609, 594),
    (-320, 776, 768, 751, 739, 724, 707, 692, 671, 651, 634, 615, 600),
    (-220, 784, 776, 759, 747, 731, 715, 699, 678, 657, 640, 620, 605),
    (-120, 782, 774, 758, 746, 731, 715, 700, 679, 659, 643, 624, 609),
    (-20, 771, 764, 749, 738, 724, 709, 695, 677, 658, 643, 626, 612),
    (80, 748, 743, 730, 721, 709, 695, 683, 667, 651, 639, 625, 614),
    (180, 717, 713, 704, 697, 687, 676, 666, 654, 642, 633, 622, 614),
    (260, 684, 682, 676, 671, 664, 657, 650, 642, 634, 627, 620, 615),
    (294, 670, 668, 664, 660, 654, 649, 644, 637, 631, 626, 620, 616),
    (327, 651, 650, 648, 646, 643, 640, 636, 631, 626, 622, 615, 609),
])


def roof_limit(x, y):
    """Clear the inside of the surveyed roof along a liner section."""
    i = int(np.clip(np.searchsorted(ROOF[:, 0], y), 1, len(ROOF) - 1))
    a, b = ROOF[i - 1], ROOF[i]
    t = np.clip((y - a[0]) / (b[0] - a[0]), 0., 1.)
    return np.interp(abs(x), ROOF_X, (1 - t) * a[1:] + t * b[1:]) - .005


def recess(x, y, centre, half, radius, width):
    """Smooth, radiused step around a rectangular moulded bay."""
    a = np.abs(x - centre[0]) - half[0] + radius
    b = abs(y - centre[1]) - half[1] + radius
    d = np.hypot(np.maximum(a, 0), max(b, 0)) + np.minimum(np.maximum(a, b), 0)
    t = np.clip(.5 + (radius - d) / width, 0, 1)
    return t * t * (3 - 2 * t)


def tray_level(x, y):
    """The rolled recess above each seat lies on a shallow, sloping plane."""
    height = .65267 + .032 * (y + .246) + .0279 * (abs(x) - .225)
    return height - .00156 * (x < 0)


def roof_draw(x, y, base):
    """One continuous draw from the centre spine to the shoulder over each door."""
    # The shoulder falls towards the rear lamp in two folds (0399).
    spine = np.interp(y, [-.91, -.835, -.754, -.71, -.60, -.51, -.36, .072, .132],
                     [.575, .561, .549, .553, .590, .606, .628, .628, .654])
    land = recess(x, y, (0., -.365), (.123, .504), .076, .080)
    h = base + land * (spine - base)
    # The outside corner of the large bay is visible above the pilot visor.
    field = recess(abs(x), y, (.248, -.164), (.148, .261), .065, .051)
    h += field * (.024 + .011 * np.exp(-((y - .033) / .064)**2))
    h -= .017 * np.exp(-((y - .127) / .047)**2) * (1 - land)
    h -= .013 * np.exp(-((y + .541) / .055)**2) * (1 - land)
    h += .013 * recess(abs(x), y, (.213, -.705), (.169, .166), .061, .052)
    # The flat tray has a narrow radiused return, visible end-on in 0405.
    for side, left, rear, front in ((1, .14756, -.41194, -.05188),
                                    (-1, .15589, -.41207, -.06263)):
        centre = (.5 * (.32068 + left), .5 * (rear + front))
        half = (.5 * (.32068 - left), .5 * (front - rear))
        shoulder = recess(side * x, y, centre, np.add(half, .021), .062, .069)
        rim = recess(side * x, y, centre, half, .04139, .020)
        h += shoulder * (tray_level(x, y) - .006 - h) + .012 * rim
    # A relief pocket above the outer end of the left channel exposes
    # the upper screw on the post cover, seen through the door in 0404.
    h += .014 * np.exp(-((x + .424) / .038)**4 - ((y - .180) / .056)**4)
    h += .012 * np.exp(-((x + .243) / .167)**6 - ((y - .176) / .042)**4)
    # The lining meets the speaker plate along a narrow rolled seam.
    # Continue the draw to the header without a step behind the plate.
    rim = recess(x, y, (0., .037), (.130, .133), .042, .078)
    rise = np.maximum(0., abs(x) - .084)
    roll = .6194 - .011 * x - .0029 * np.clip((y - .061) / .044, 0., 1.)
    roll += .28 * max(0., y - .106) + 4.0 * rise**2
    return h + rim * (roll - h)


# Centres of the four screws in the channel above the door (0399 and 0405).
RAIL = np.array([(-.5725, .4859, .4949), (-.346, .4884, .5068),
                 (-.0713, .449, .5068), (.0926, .4227, .4991)])


def rail_land(y, side):
    """Inner edge and centre height shared by the rolled liner and retainer."""
    stations, lateral, heights = RAIL.T
    x = np.interp(y, stations, lateral) + .0023
    z = np.interp(y, stations, heights)
    if y > .0926:
        x = .425 + .41 * (y - .0926)
        z = .499 + .062 * (y - .094)
    if side < 0:
        z += .005 * np.exp(-((y - .061) / .044)**2)
    return x, z


def shoulder(y, x, ceiling):
    """Turn the last courses of the tray down onto the retaining strip."""
    blend = np.clip((y + .716) / .120, 0., 1.)
    if not blend:
        return
    blend = blend**2 * (3 - 2 * blend)
    # A quarter ellipse tangent to the shallow field and the door post,
    # continuing vertically past the outlet. Both faces share every edge.
    for side in (-1, 1):
        run = slice(-10, None) if side > 0 else slice(9, None, -1)
        width, z = rail_land(y, side)
        width -= .002
        width += .012 * np.exp(-((y + .506) / .062)**4)
        start = abs(x[run][0])
        h = ceiling[run][0]
        angle = np.linspace(0., np.pi/2, 8)
        radius = min(.070, .64 * (h - z))
        wall = np.r_[start + (width - start)*np.sin(angle), width + .0008, width + .002]
        lip = np.r_[h - radius*(1 - np.cos(angle)), z + .029, z + .006]
        x[run] += blend * (side * wall - x[run])
        ceiling[run] += blend * (lip - ceiling[run])


def liner(part):
    loops = []
    # Concentrate stations at the ends of the shallow tray and the header.
    stations = np.r_[np.linspace(-1.205, -.475, 16, endpoint=False),
                     np.linspace(-.475, -.365, 15, endpoint=False),
                     np.linspace(-.365, -.112, 10, endpoint=False),
                     np.linspace(-.112, -.011, 15, endpoint=False),
                     np.linspace(-.011, .084, 7, endpoint=False),
                     np.linspace(.084, .143, 9, endpoint=False), np.linspace(.143, .204, 6)]
    # Sample the rounded walls of the two trays more closely than their flats.
    positive = np.interp(np.arange(1, 46), [0, 6, 16, 20, 23, 29, 36, 45],
                         [0., .113, .185, .224, .254, .300, .344, .477])
    axis = np.r_[-positive[::-1], 0., positive]
    for y in stations:
        crown, width = (np.interp(y, STATIONS[:, 0], c) for c in STATIONS[:, 1:].T)
        x = axis + np.sign(axis) * np.maximum(abs(axis) - .344, 0) * (width - .477) / .133
        t = abs(x) / width
        fall = .027 * t**2 + .079 * t**12
        turn = np.interp(y, [.010, .054, .095, .145, .185, .208, .230, .278, .344],
                         [0, .10, .40, .86, 1, 1, .90, .46, 0])
        base = crown - fall - .024 - turn * np.maximum(0, crown - fall - .662)
        ceiling = roof_draw(x, y, base)
        shoulder(y, x, ceiling)
        # Form the socket after turning down the shoulder. The wall
        # must stay behind the upper rim of the inclined nozzle.
        dome = np.exp(-((abs(x) - .453) / .057)**6 - ((y + .506) / .066)**6)
        # The internal wing nose begins at |x|=.478. Curve back down
        # before it reaches that join, just behind the outlet rim.
        dome *= np.clip((.478 - abs(x)) / .019, 0., 1.)
        ceiling += dome * np.maximum(0., .621 - ceiling) * np.clip((ceiling - .540) / .040, 0., 1.)
        # Leave the rounded end of the left post cap clear of the return.
        ceiling += .012 * np.exp(-((x + .420) / .043)**4 - ((y - .157) / .044)**4)
        # Section 6 measures to the liner, away from the lamp housings.
        # Form shallow pockets under the 48-inch crown rather than letting
        # the fabric climb all the way to the wing skin between the ribs.
        cap = .6382 - np.interp(y, [.10, .2], [.0188, 0.]) * np.clip((.414 - abs(x)) / .254, 0., 1.)
        if y > -.57:
            field = recess(abs(x), y, (.242, -.169), (.154, .272), .065, .047)
            well = recess(abs(x), y, (.239, -.232), (.082, .175), .040, .021)
            blend = np.clip((abs(x) - .085) / .055, 0., 1.)
            target = cap - blend * (.024 - .015 * field - .009 * well)
            ceiling += np.clip((y + .57) / .07, 0., 1.) * np.minimum(0., target - ceiling)
        # The lamp plate follows the inner land. The backing stays below
        # the outer roof even where the 48-inch land rises above the old one.
        ceiling += np.clip((.414 - abs(x)) / .254, 0., 1.) * np.interp(
            y, [-1.2, -.86, -.70, -.57, .1, .2], [0., -.034, -.034, .0188, .0188, 0.])
        outer = roof_limit(x, y)
        # Ease into the sloping roof away from the moulded tray.
        ceiling -= .004 * np.logaddexp(0., (ceiling - outer + .007) / .004)
        # Keep the hidden skin outboard of the vertical return. Its
        # sparse triangles must clear the recessed face between samples.
        spread = np.clip((np.abs(x) - .35) / .07, 0., 1.)
        spread *= np.clip((y + .710) / .110, 0., 1.)
        back = x + np.sign(x)*spread*np.minimum(.019, .509 - np.abs(x))
        top_z = np.minimum(roof_limit(back, y), np.maximum(crown - fall + .020, ceiling + .016))
        top = np.column_stack([back, np.full_like(x, y), top_z])
        bottom = np.column_stack([x, np.full_like(x, y), ceiling])
        loops.append(np.vstack((top, bottom[::-1])))
    ceiling_shell(part("Liner", "Headliner"), np.array(loops))


def ceiling_shell(mesh, loops):
    """Keep the cabin face and all boundary stations, coarsen only the buried crown."""
    from surfaces import triangles

    height, width = len(loops), loops.shape[1] // 2
    # The visible side, edge rolls and end caps retain their own normals.
    for start, end in ((width - 1, width), (width, 2 * width - 1),
                       (2 * width - 1, 2 * width)):
        strip = loops[:, np.arange(start, end + 1) % (2 * width)]
        ids = np.arange(strip.size // 3).reshape(strip.shape[:2])
        mesh.add(strip, triangles(ids[:-1, :-1], ids[:-1, 1:], ids[1:, 1:], ids[1:, :-1]))
    a = np.arange(width - 1)
    b = 2 * width - 1 - a
    ends = triangles(a, a + 1, b - 1, b)
    mesh.add(loops[0], ends[:, ::-1])
    mesh.add(loops[-1], ends)

    # Stitch blocks to the dense perimeter without T junctions. Each
    # interior block is two triangles, or a fan along a retained edge.
    top = loops[:, :width]
    faces = []
    rows = np.linspace(0, height - 1, 13, dtype=int)
    cols = np.linspace(0, width - 1, 12, dtype=int)
    grid = np.arange(width * height).reshape(height, width)
    for y, h in zip(rows[:-1], rows[1:]):
        for x, w in zip(cols[:-1], cols[1:]):
            rim = [grid[y, x], grid[y, w], grid[h, w], grid[h, x]]
            if y and x and h < height - 1 and w < width - 1:
                faces.extend(((rim[0], rim[1], rim[2]), (rim[0], rim[2], rim[3])))
                continue
            edges = (grid[y, x:w], grid[y:h, w], grid[h, w:x:-1], grid[h:y:-1, x])
            dense = (y == 0, w == width - 1, h == height - 1, x == 0)
            ring = np.concatenate([e if keep else e[:1] for e, keep in zip(edges, dense)])
            # An interior vertex avoids thin triangles at the corner blocks.
            mid = grid[(y + h) // 2, (x + w) // 2]
            faces.extend((mid, u, v) for u, v in zip(ring, np.roll(ring, -1)))
    used, ids = np.unique(np.array(faces), return_inverse=True)
    mesh.add(top.reshape(-1, 3)[used], ids.reshape(-1, 3))


def cabin_lamp(assembly, name, centre, direction, button):
    """Seat an aimable flood or the fixed dome in its own bezel and push switch."""
    lamp = assembly.group("Cabin/Lining/" + name)
    front = name != "Dome"
    lens = .001 * np.array(centre)
    axis = unit(np.array(direction))
    socket = -Z if front else unit(-.026 * X + .066 * Y - Z)
    radius = .01845 if front else .01775
    angle = np.arange(48) * (np.pi / 24)

    def rim(depth, normal, r):
        first = unit(X - np.dot(X, normal) * normal)
        return (lens + depth * normal + np.outer(r * np.cos(angle), first)
                + np.outer(r * np.sin(angle), np.cross(normal, first)))

    # The outer collar stays flush with the plate. The bright inner lip
    # and convex lens share the individual measured aiming direction.
    outer = .0325 if front else .031
    lamp("AnodizedBlack", "Ring").loft([
        rim(-.014, socket, outer - .002), rim(-.006, socket, outer),
        rim(-.002, socket, outer), rim(0, socket, outer - .002),
        rim(.0005, socket, .026), rim(-.001, socket, .023),
        rim(-.012, socket, .023),
    ], closed=True)
    seat = "Swivel" if front else "Socket"
    lamp("BlackGloss", seat).revolve(lens, axis, [
        (-.010, .024), (-.004, .024), (0., .0235), (.0016, .022),
        (.0016, radius + .001), (.001, radius), (-.010, radius)], 40, True)
    lamp("Brushed", "Reflector").revolve(lens, axis, [
        (-.005, radius), (.001, radius + .0001), (.0012, radius - .0006),
        (-.001, radius - .0014), (-.005, radius - .002)], 40, True)
    lamp("WhiteJewel", "Lens").revolve(lens, axis, [
        (-.003, radius), (-.0008, radius), (.0002, radius * .86),
        (.0015, radius * .61), (.0022, radius * .32), (.0024, .001)], 40)
    lamp("AnodizedBlack", "Switch").revolve(.001 * np.array(button), socket, [
        (-.004, .0086), (.0006, .0086), (.0015, .0077), (.0015, .0043),
        (.005, .0042), (.0058, .0036), (.006, .002)], 24)


def lights(assembly):
    """Independent clear lenses fitted to the projected rims in 0399, 0400, 0403 and 0405."""
    cabin_lamp(assembly, "FloodLeft", (-4.31, -152.93, 612.14),
               (.11, -.05, -1.), (-31.2, -215., 618.9))
    cabin_lamp(assembly, "FloodRight", (-.82, -279.32, 612.42),
               (.10, .12, -1.), (30.6, -215., 618.9))
    cabin_lamp(assembly, "Dome", (-19.62, -753.22, 530.97),
               (.09, -.003, -1.), (17., -706., 550.))


def console(part):
    """Sweep the shallow lip of the common lamp and speaker plate (0399, 0403, 0405)."""
    along = Y
    down = np.cross(along, X)

    def face(y):
        return np.array([.0004, y, .6194])

    loops = []
    for y, width, bottom, top in (
        (-.864, .066, .557, .577), (-.818, .126, .559, .599),
        (-.785, .128, .541, .602), (-.722, .132, .544, .609),
        (-.610, .143, .587, .626), (-.513, .149, .600, .646),
        (-.356, .158, .621, .639), (-.280, .165, .620, .640),
        (-.160, .168, .6185, .640), (-.120, .169, .618, .640),
        (-.100, .169, .615, .640), (-.080, .170, .612, .637),
        (-.064, .170, .6126, .635)
    ):
        top = min(top, bottom + .021)
        u, v = rounded(width, top - bottom, .005, 4).T
        loops.append(np.column_stack([u - .003, np.full_like(u, y), (bottom + top) / 2 - v]))
    # The front seam bows out in the middle. The pilot corner turns
    # sooner than the passenger corner, visible in both 0403 and 0405.
    # Stations give forward distance, left and right edges and face Z.
    for y, left, right, z in (
        (-30, -87.7, 83.2, 613), (-6, -89.4, 82.9, 613), (13, -89.6, 82.8, 613),
        (32, -88.9, 82.9, 613), (51, -87.0, 83.2, 613), (61, -85.7, 83.4, 613),
        (70, -84.6, 83.6, 613), (79, -82.7, 83.1, 613), (85, -80.5, 82.2, 613),
        (89, -77.4, 80.7, 613), (92, -73.5, 79.1, 613), (95, -67, 76.4, 613),
        (98, -57, 71.5, 613.1), (100, -48, 66.6, 613.4), (101.7, -38, 60, 614),
        (102.8, -29, 55, 614.5), (103.5, -14, 49, 615.3), (104, 24, 42, 616.7)
    ):
        u, v = rounded(right - left, 11, 4.4, 4).T
        loops.append(.001 * np.column_stack([u + (left + right) / 2, np.full_like(u, y), z + 5.5 - v]))
    part("Liner", "Console").loft(loops)
    speaker = np.array([-.0006, .0102, .6120])
    part("Liner", "SpeakerFlange").revolve(speaker, down, [
        (-.001, .055), (.0005, .054), (.001, .053), (.0008, .051), (-.001, .051)], 64, True)
    part("WindowTaupe").revolve(speaker, down, [
        (0, .052), (.001, .0518), (.0012, .051), (0, .050)], 56, True)
    part("Speaker").bar(speaker, speaker + .001 * down, .051, 64)
    # Woven grille extends to the rolled rim.
    for offset in np.linspace(-.050, .050, 41):
        dx = np.sqrt(.051**2 - offset**2)
        p = speaker + .001 * down + offset * along
        part("Retainer", "Weave").bar(p - dx * X, p + dx * X, .00044, 6)
    retaining_screw(part, face(-.215), down, .0036)
    retaining_screw(part, np.array([.001, -.844, .558]), down, .0036)
    screw = np.array([-.00225, .08965, .6139])
    part("DoorTrim", "SpeakerWasher").revolve(screw, down, [
        (.0003, .0079), (.001, .0077), (.0014, .0072), (.0015, .004)], 28, True)
    retaining_screw(part, screw, down, .0041)
    belt_anchor(part)


def belt_anchor(part):
    """0399 and 0405. Both webs emerge through the curved underside of one shell."""
    # Sections in mm. The front screw sits well above the web exits.
    u = np.array([-1, -.988, -.93, -.80, -.63, -.45, -.26, -.11, 0,
                  .11, .26, .45, .63, .80, .93, .988, 1])
    # The land surrounding the front fastener bows further forward.
    stations = [-1, -.63, 0, .63, 1]
    x = 11.9 + 76 * u + np.interp(u, stations, [-.4, 2.6, -.3, -2.2, 4.3])
    inset = 29 - np.sqrt(29**2 - np.maximum(76 * abs(u) - 47, 0)**2)
    front, rear = -443.3 - inset - 9 * u**2, -572.1 + inset
    front = front + np.interp(u, stations, [-6, -2.9, 4.7, 2.7, -5])

    def crown(offset):
        t = (np.sqrt((offset / 65.4)**2 + .013) - .10) / .90
        return -519 + 12.8 * t, 569.7 + 19.6 * t - 7 * np.minimum(offset / 65.4, 0)**2

    def strip(y, z):
        return np.column_stack((x, y, z))

    y, z = crown(np.clip(76 * u, -65.4, 65.4))
    z = z - 4 * np.clip((abs(76 * u) - 65.4) / 10.6, 0, 1)
    rim = 606 - 7 * u**2
    rings = [strip(front - 2.5, 614 - 6 * u**2), strip(front, 612 - 6 * u**2),
             strip(front, rim + 2), strip(front - 2, rim), strip(front - 8, rim - 1 - 2 * u**2),
             strip(y + 13, z + 5), strip(y + 5, z + .3), strip(y - 6, z),
             strip(rear + 17, 568.3 + 8 * u**4), strip(rear + 3, 569.3 + 6 * u**4),
             strip(rear, 571.3 + 6 * u**4), strip(rear, 578 + 11 * u**4),
             strip(rear + 3, 580 + 11 * u**4)]
    part("DoorTrim", "BeltAnchor").loft(.001 * np.array(rings[::-1]).transpose(1, 0, 2))
    slope = unit(Y + .25 * Z)
    part("Liner", "AnchorBase").box((.010, -.509, .604), (.125, .022, .114),
                                    .032, 5, (X, np.cross(X, slope), -slope), .008)
    for side in (-1, 1):
        slot = []
        for offset in side * np.linspace(4, 60, 9):
            y, z = crown(offset)
            slot.append((11.9 + offset, y, z))
        part("Retainer").sweep(.001 * np.array(slot), 1., Y, section=rounded(.009, .003, .001, 2))
        retaining_screw(part, np.array([.0119 + side * .018, -.556, .5688]), -Z, .0046)
    retaining_screw(part, np.array([.008, -.447, .6058]), -Z, .0054)


def visor_arm(part, side, deployed):
    """0403–0405. Flat roof channel, tapered tongue, pivot and sliding clamp."""
    out = side * X
    # The metal plate is recessed in the cream header. Its tongue reaches
    # forward into the glass area, leaving daylight above the clamp.
    # Measured ends of the two channels. The right-hand channel drops
    # toward the post. Its tongue joins the rail further inboard (0405).
    if side > 0:
        mount = .341 * out + .202 * Y + .616 * Z
        ends = ((.149, .202, .612), (.375, .200, .611))
    else:
        mount = .3507 * out + .2048 * Y + .6182 * Z
        ends = ((.156, .2048, .6182), (.381, .2048, .6205))
    black = part("AnodizedBlack")
    # Flanged slipper bolted to the underside of the trim. The web
    # carries the hinge out past the leading lip of the channel.
    foot = mount + .005 * Y + .006 * Z
    black.box(foot, (.064, .034, .007), .003, 3, bevel=.001)
    black.bar(foot + .021 * out - .004 * Z, foot + .021 * out - .006 * Z, .0054, 16)
    black.box(mount + .034 * Y - .001 * Z, (.021, .029, .006), .002, 3)
    loops = []
    for x, y, z in ends:
        u, v = rounded(.013, .0115, .002, 3).T
        loops.append(x * out + (y - .0065) * Y + (z + .00575) * Z
                     + np.outer(u, Y) + np.outer(v, side * Z))
    black.loft(loops)
    # Through-hole in the tongue. Run the inner rim back through the
    # bracket to the lower face and keep a narrow web either side.
    rim = []
    for y, w in ((-.012, .028), (.002, .025), (.014, .024),
                 (.043, .016), (.051, .012)):
        rim.append([w, y])
    rim = np.array(rim + [[-x, y] for x, y in reversed(rim)])
    slot = np.array([0., .009])
    hole = slot + .011 * unit(rim - slot)
    black.loft([mount + np.outer(points[:, 0], X) + np.outer(points[:, 1], Y) + z * Z
                for points, z in ((rim, 0), (rim, .004), (hole, .004), (hole, 0))], closed=True)
    part("BlackGloss", "VisorHinges").bar(mount + .024 * Y - .002 * Z,
                                          mount + .024 * Y + .002 * Z, .0036, 12)
    # In the forward pose the clamp is inboard of the pin. Swinging
    # it toward the door carries the whole slider around that pin.
    if side < 0:
        angles = (-96.93, .81, 107.69) if deployed is True else (-.37, 3.01, 18.60)
    elif deployed == "folded":
        # The transparent pane swings aft of the slider in 0405.
        angles = (.67, -4.38, 139.58)
    else:
        angles = (1.65, -1.07, 36.18) if deployed else (2.99, .02, 17.5)
    yaw, dip, tilt = np.radians(angles)
    u = np.cos(dip) * (np.cos(yaw) * X - side * np.sin(yaw) * Y) - side * np.sin(dip) * Z
    pin = .366 * out + .250 * Y + .601 * Z
    if side > 0:
        pin += .001 * X + .0038 * Y + .0026 * Z
        if deployed == "folded":
            # Pivot arm swung inboard under the track in 0405.
            pin += -.009 * X + .0049 * Z
    else:
        pin += -.0035 * X + .0045 * Y - .00255 * Z
    pivot = pin - side * .0165 * u
    heel = mount + .043 * Y
    black.bar(heel - .003 * Z, heel + .001 * Z, .008, 24)
    black.bar(pin, heel + .0015 * Z, .006, 14)
    black.bar(pin, pivot, .006, 12)
    across = unit(np.cross(Z, u))
    black.box(pivot + .004 * side * u, (.032, .024, .020), .004, 3,
              (u, across, np.cross(u, across)), .002)
    part("Chrome").bar(pivot - .012 * across, pivot - .0128 * across, .003, 12)
    # The front of the slider tapers towards the tip in 0404. Its
    # shallow channel rises 1.48 mm per 100 mm relative to the blade.
    along = unit(u - side * .0148 * Z)
    across = unit(np.cross(Z, along))
    axes = (along, across, np.cross(along, across))
    rail = part("VisorRail")
    centre = pivot - .129 * side * along
    rail.box(centre - .0092 * Z, (.233, .013, .0147), .003, 4, axes, .001)
    rail.box(centre - .004 * Z + .005 * across, (.226, .006, .014), .002, 3, axes)
    recess = centre - .0066 * across - .007 * side * along - .0108 * Z
    black.box(recess, (.164, .0006, .0047), .002, 3, axes)
    for edge in (-.0025, .0025):
        rail.box(recess + edge * Z, (.164, .002, .001), .0004, 2, axes)
    if side > 0:
        pin = pivot - .0596 * u - .004 * Z
        normal = -.87 * across - .493 * Z
        part("Chrome").bar(pin, pin + .016 * normal, .0017, 10)
        part("Red").bar(pin + .013 * normal, pin + .0197 * normal, .005, 12)
    return pivot, u, tilt


def visors(assembly, part, deployed):
    acrylic = assembly.group("Cabin/Lining", "cabin_glass")("VisorTint", "SunVisors")
    # The port end reaches behind the cover. Its exposed face is
    # 34 mm tall at the screw and meets the top of the rail in 0404.
    rails = []
    for x, y, bottom in ((-.400, .166, .632), (-.398, .164, .630),
                         (-.387, .163, .630), (-.290, .162, .628),
                         (-.154, .166, .625), (0., .172, .622),
                         (.149, .178, .621), (.341, .178, .624),
                         (.394, .177, .624), (.407, .179, .625)):
        # Broad flat on the cabin side, bevel underneath above the channel.
        rails.append([(x, y, .656), (x, y, bottom + .006),
                      (x, y + .0015, bottom + .003), (x, y + .006, bottom),
                      (x, y + .026, bottom), (x, y + .031, bottom + .002),
                      (x, y + .032, .656)])
    part("DoorTrim").loft(rails)
    for side in (-1, 1):
        pivot, u, tilt = visor_arm(part, side, deployed)
        # Parked by default. The mitre clears the black vent at the post.
        # Park just above level sight. The second hinge turns independently
        # of the horizontal pivot visible in 0399, 0404 and 0405.
        lateral = unit(np.cross(Z, u))
        down = np.cos(tilt) * lateral - np.sin(tilt) * np.cross(u, lateral)
        pane = [(.012, 0), (.252, 0), (.261, .008), (.261, .221), (.258, .229),
                (.062, .229), (.054, .226), (-.017, .150), (-.020, .143),
                (-.018, .041), (-.015, .030), (0., .008)]
        points = [pivot - x * side * u + z * down for x, z in pane]
        acrylic.cap(np.array(points[::side]))
        # Round black outlets above the door tops, behind the visors.
        p = np.array([side * .464, -.506, .582])
        axis = unit(-side * X - .35 * Z)
        part("Liner").bar(p - .030 * axis, p, .037, 24, tip=.028)
        part("AnodizedBlack").revolve(p, axis, [(0, .025), (.005, .024), (.009, .021),
                                               (.009, .018), (0, .017)], 32, True)
        part("Yoke").bar(p, p + .004 * axis, .018, 24)


def build(assembly, part, deployed=False):
    liner(part)
    console(part)
    lights(assembly)
    visors(assembly, part, deployed)

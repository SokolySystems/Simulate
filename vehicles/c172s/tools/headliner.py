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
    # Turn the liner up behind the side outlet before it meets the
    # shoulder. The old low roll masked the upper half of the nozzle.
    dome = np.exp(-((abs(x) - .468) / .058)**4 - ((y + .506) / .063)**4)
    h += dome * np.maximum(0, .624 - h)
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
    return h


def liner(part):
    loops = []
    # Concentrate stations at the ends of the shallow tray and the header.
    stations = np.r_[np.linspace(-1.205, -.475, 18, endpoint=False),
                     np.linspace(-.475, -.365, 20, endpoint=False),
                     np.linspace(-.365, -.112, 13, endpoint=False),
                     np.linspace(-.112, -.011, 20, endpoint=False),
                     np.linspace(-.011, .129, 12, endpoint=False), np.linspace(.129, .344, 10)]
    # Sample the rounded walls of the two trays more closely than their flats.
    positive = np.interp(np.arange(1, 51), [0, 7, 18, 24, 27, 34, 41, 50],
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
        top_z = np.maximum(crown - fall + .006, ceiling + .004)
        top = np.column_stack([x, np.full_like(x, y), top_z])
        bottom = np.column_stack([x, np.full_like(x, y), ceiling])
        loops.append(np.vstack((top, bottom[::-1])))
    part("Liner", "Headliner").brow(loops, hard_sides=True)


def rear_lamp(part):
    """The reflector swivels in a shallow black socket, seen from both sides in 0399–0400."""
    centre = np.array([-.0168, -.7548, .5368])
    socket = unit(-.026 * X + .066 * Y - Z)
    axis = unit(.082 * X + .003 * Y - Z)
    angle = np.arange(48) * (np.pi / 24)

    def rim(origin, normal, radius):
        first = unit(X - np.dot(X, normal) * normal)
        return (origin + np.outer(radius * np.cos(angle), first)
                + np.outer(radius * np.sin(angle), np.cross(normal, first)))

    bulb = centre - .004 * Z
    part("AnodizedBlack", "LampRings").loft([
        rim(centre - .013 * socket, socket, .030), rim(centre, socket, .031),
        rim(bulb, axis, .025), rim(bulb + .001 * axis, axis, .020),
        rim(bulb, axis, .017), rim(centre - .013 * socket, socket, .017),
    ], closed=True)
    part("Brushed").revolve(bulb, axis, [(-.006, .018), (0, .017), (-.003, .014),
                                         (-.006, .014)], 32, True)
    part("WhiteJewel").revolve(bulb, axis, [(-.006, .015), (-.003, .014), (-.001, .009)], 32)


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
        (-.064, .170, .6126, .635), (.071, .170, .613, .636),
        (.082, .166, .6131, .638), (.092, .155, .6136, .641),
        (.098, .139, .615, .644), (.101, .119, .619, .645)
    ):
        top = min(top, bottom + .021)
        u, v = rounded(width, top - bottom, .005, 4).T
        loops.append(np.column_stack([u - .003, np.full_like(u, y), (bottom + top) / 2 - v]))
    part("Liner", "Console").loft(loops)
    speaker = np.array([-.0006, .0112, .6127])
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
    rear_lamp(part)
    for x, y, z in ((-.0030, -.1527, .6220), (-.0013, -.2798, .6228)):
        p = np.array([x, y, z])
        part("AnodizedBlack", "LampRings").revolve(p, down, [
            (-.001, .033), (.005, .033), (.010, .031), (.012, .028),
            (.012, .024), (.009, .022), (-.001, .022)], 40, True)
        part("Brushed").revolve(p, down, [(0, .022), (.007, .022), (.006, .019), (0, .018)], 32, True)
        part("WhiteJewel").revolve(p, down, [(.0002, .020), (.005, .019), (.007, .009)], 32)
    for x in (-.0316, .0302):
        p = face(-.215) + x * X
        part("Retainer").bar(p, p + .002 * down, .0075, 18)
        part("Yoke", "LightSwitches").revolve(p, down, [(.001, .004), (.004, .004), (.005, .003)])
    retaining_screw(part, face(-.215), down, .0036)
    retaining_screw(part, np.array([.001, -.844, .558]), down, .0036)
    retaining_screw(part, face(.0905) + .007 * down + .0016 * X, down, .0036)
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
        ends = ((.149, .199, .611), (.375, .196, .608))
    else:
        mount = .3507 * out + .2048 * Y + .6182 * Z
        ends = ((.156, .2048, .6182), (.381, .2048, .6205))
    black = part("AnodizedBlack")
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
                 (.043, .023), (.051, .017)):
        rim.append([w, y])
    rim = np.array(rim + [[-x, y] for x, y in reversed(rim)])
    slot = np.array([0., .005])
    hole = slot + .009 * unit(rim - slot)
    black.loft([mount + np.outer(points[:, 0], X) + np.outer(points[:, 1], Y) + z * Z
                for points, z in ((rim, 0), (rim, .004), (hole, .004), (hole, 0))], closed=True)
    part("BlackGloss", "VisorHinges").bar(mount + .024 * Y - .002 * Z,
                                          mount + .024 * Y + .002 * Z, .0036, 12)
    # In the forward pose the clamp is inboard of the pin. Swinging
    # it toward the door carries the whole slider around that pin.
    if side < 0:
        angles = (-98.37, -.69, 106.16) if deployed is True else (-.37, 3.01, 17.20)
    elif deployed == "folded":
        # The transparent pane swings aft of the slider in 0405.
        angles = (.52, -4.62, 141.08)
    else:
        angles = (1.65, -1.07, 36.18) if deployed else (2.99, .02, 17.5)
    yaw, dip, tilt = np.radians(angles)
    u = np.cos(dip) * (np.cos(yaw) * X - side * np.sin(yaw) * Y) - side * np.sin(dip) * Z
    pin = .366 * out + .250 * Y + .601 * Z
    if side > 0:
        pin += .001 * X + .0038 * Y + .0026 * Z
    else:
        pin += -.0016 * X + .0045 * Y - .00055 * Z
    pivot = pin - side * .0165 * u
    heel = mount + .043 * Y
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
    part("DoorTrim").box((0, .191, .635), (.826, .029, .017),
                         .007, 5, bevel=.004)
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
    visors(assembly, part, deployed)

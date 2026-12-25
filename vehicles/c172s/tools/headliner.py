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


def liner(part):
    loops = []
    for y in np.linspace(STATIONS[0, 0], STATIONS[-1, 0], 65):
        crown, width = (np.interp(y, STATIONS[:, 0], c) for c in STATIONS[:, 1:].T)
        x = np.linspace(-width, width, 53)
        t = abs(x) / width
        fall = .027 * t**2 + .079 * t**12
        ceiling = crown - fall
        # Two nested draws over each front seat, and a shallower aft bay.
        for pos, half, depth, roll in (
            ((.251, -.099), (.157, .337), .016, .055),
            ((.251, -.094), (.121, .285), .007, .035),
            ((.213, -.705), (.169, .218), .012, .048),
        ):
            ceiling += depth * recess(abs(x), y, pos, half, .064, roll)
        # 0403–0405. The liner turns down in one draw across the
        # windscreen. A thin cream moulding closes the draw at the rails.
        t = np.interp(y, [.010, .054, .095, .145, .185, .208, .230, .278, .344],
                     [0, .10, .40, .86, 1, 1, .90, .46, 0])
        ceiling -= t * np.maximum(0, ceiling - .662)
        top = np.column_stack([x, np.full_like(x, y), crown + .006 - fall])
        bottom = np.column_stack([x, np.full_like(x, y), ceiling - .024])
        loops.append(np.vstack((top, bottom[::-1])))
    part("Liner", "Headliner").brow(loops, hard_sides=True)


def console(part):
    # 0399, 0403, 0405. Lowered centre tray, with a step at the speaker.
    along = Y
    down = np.cross(along, X)
    axes = (X, -down, -along)

    def face(y):
        return np.array([.001, y, .624])

    loops = []
    for y, width, bottom, top in (
        (-.864, .066, .557, .577), (-.818, .126, .559, .599),
        (-.610, .143, .587, .626), (-.513, .149, .600, .646),
        (-.356, .158, .624, .654), (-.118, .168, .624, .686),
        (.072, .176, .624, .705), (.098, .164, .626, .708), (.118, .127, .643, .712)
    ):
        u, v = rounded(width, top - bottom, .010, 5).T
        loops.append(np.column_stack([u, np.full_like(u, y), (bottom + top) / 2 - v]))
    part("Liner", "Console").loft(loops)
    # Stepped flange around the forward grille, rolling down into the lamp bay.
    part("Liner", "SpeakerFlange").box(face(.011) + .001 * down,
                                       (.166, .016, .210), .036, 6, axes, .007)
    speaker = face(.011) + .009 * down
    part("WindowTaupe").revolve(speaker, down, [(-.002, .056), (.002, .055), (.003, .054),
                                               (.001, .051), (-.002, .051)], 56, True)
    part("Speaker").bar(speaker, speaker + .001 * down, .051, 64)
    # Woven grille extends to the rolled rim.
    for offset in np.linspace(-.050, .050, 41):
        dx = np.sqrt(.051**2 - offset**2)
        p = speaker + .001 * down + offset * along
        part("Retainer").bar(p - dx * X, p + dx * X, .00044, 6)
    for y, z in ((-.157, .626), (-.281, .623), (-.754, .560)):
        p = np.array([.001, y, z])
        part("AnodizedBlack", "LampRings").revolve(p, down, [
            (-.001, .033), (.005, .033), (.010, .031), (.012, .028),
            (.012, .024), (.009, .022), (-.001, .022)], 40, True)
        part("Brushed").revolve(p, down, [(0, .022), (.007, .022), (.006, .019), (0, .018)], 32, True)
        part("WhiteJewel").revolve(p, down, [(.0002, .020), (.005, .019), (.007, .009)], 32)
    for x in (-.0315, .0315):
        p = face(-.2175) + x * X
        part("Retainer").bar(p, p + .002 * down, .0075, 18)
        part("Yoke", "LightSwitches").revolve(p, down, [(.001, .004), (.004, .004), (.005, .003)])
    retaining_screw(part, face(-.2175), down, .0036)
    retaining_screw(part, np.array([.001, -.844, .558]), down, .0036)
    retaining_screw(part, face(.090) + .009 * down, down, .0036)
    # One overhead shroud guides both front belts.
    cover = face(-.502) + .016 * down
    part("Liner", "AnchorBase").box(cover - .012 * down, (.149, .035, .137), .034, 6, axes, .009)
    part("DoorTrim", "BeltAnchor").box(cover + .005 * down, (.144, .034, .128), .035, 6, axes, .012)
    for side in (-1, 1):
        p = cover + side * .032 * X
        part("Retainer").box(p + .0225 * down, (.041, .002, .008), .003, 4, axes)
    for y in (-.049, .049):
        retaining_screw(part, cover + y * along + .022 * down, down, .003)


def visor_arm(part, side):
    """0403–0405. Flat roof channel, tapered tongue, pivot and sliding clamp."""
    out = side * X
    # The metal plate is recessed in the cream header. Its tongue reaches
    # forward into the glass area, leaving daylight above the clamp.
    mount = .3505 * out + .205 * Y + .6173 * Z
    black = part("AnodizedBlack")
    black.box(mount - .082 * out - .00675 * Y + .00525 * Z,
              (.221, .0135, .0105), .002, 3, bevel=.001)
    # Through-hole in the tongue. Run the inner rim back through the
    # bracket to the lower face and keep a narrow web either side.
    rim = []
    for y, w in ((-.010, .028), (.002, .028), (.013, .016),
                 (.043, .0075), (.051, .006)):
        rim.append([w, y])
    rim = np.array(rim + [[-x, y] for x, y in reversed(rim)])
    slot = np.array([0., .005])
    hole = slot + .0085 * unit(rim - slot)
    black.loft([mount + np.outer(points[:, 0], X) + np.outer(points[:, 1], Y) + z * Z
                for points, z in ((rim, 0), (rim, .004), (hole, .004), (hole, 0))], closed=True)
    part("BlackGloss", "VisorHinges").bar(mount + .019 * Y - .002 * Z,
                                          mount + .019 * Y + .002 * Z, .0036, 12)
    pivot = .3515 * out + .2513 * Y + .6012 * Z
    black.bar(pivot, pivot + .016 * Z, .006, 14)
    black.box(pivot - .004 * out, (.028, .019, .018), .004, 3, bevel=.002)
    part("Chrome").bar(pivot - .0095 * Y, pivot - .010 * Y, .003, 12)
    u = unit(X - side * .035 * Y)
    axes = (u, np.cross(Z, u), Z)
    bar = pivot - side * .127 * u
    rail = part("VisorRail")
    rail.box(bar, (.240, .011, .016), .004, 4, axes, .002)
    for edge in (-.005, .005):
        rail.box(bar - .006 * axes[1] + edge * Z, (.226, .003, .005), .002, 3, axes, .001)
    black.box(bar - .0055 * axes[1], (.168, .001, .004), .0018, 3, axes)
    if side > 0:
        part("Red").bar(pivot - .048 * out - .005 * Z, pivot - .048 * out - .014 * Z, .005, 10)
    return pivot, u


def visors(assembly, part):
    acrylic = assembly.group("Cabin/Lining", "cabin_glass")("VisorTint", "SunVisors")
    part("DoorTrim").box((0, .191, .635), (.826, .029, .017),
                         .007, 5, bevel=.004)
    for side in (-1, 1):
        pivot, u = visor_arm(part, side)
        # Both swung forward. The mitre clears the black vent at the post.
        # Park just above level sight. The second hinge turns independently
        # of the horizontal pivot visible in 0399, 0404 and 0405.
        tilt = np.radians(18.)
        down = np.cos(tilt) * np.cross(Z, u) - np.sin(tilt) * Z
        pane = [(0, 0), (.253, 0), (.259, .005), (.259, .217), (.254, .222),
                (.062, .222), (.056, .220), (-.004, .144), (-.006, .138), (-.006, .006)]
        points = [pivot - x * side * u + z * down for x, z in pane]
        acrylic.cap(np.array(points[::side]))
        # Round black outlets above the door tops, behind the visors.
        p = np.array([side * .464, -.506, .582])
        axis = unit(-side * X - .35 * Z)
        part("Liner").bar(p - .030 * axis, p, .037, 24, tip=.028)
        part("AnodizedBlack").revolve(p, axis, [(0, .025), (.005, .024), (.009, .021),
                                               (.009, .018), (0, .017)], 32, True)
        part("Yoke").bar(p, p + .004 * axis, .018, 24)


def build(assembly, part):
    liner(part)
    console(part)
    visors(assembly, part)

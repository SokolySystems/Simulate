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
    for y in np.linspace(STATIONS[0, 0], STATIONS[-1, 0], 89):
        crown, width = (np.interp(y, STATIONS[:, 0], c) for c in STATIONS[:, 1:].T)
        x = np.linspace(-width, width, 69)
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
        (-.864, .066, .548, .577), (-.818, .126, .551, .599),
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
    retaining_screw(part, np.array([-.029, -.807, .554]), down, .0036)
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
    mount = .3555 * out + .207 * Y + .618 * Z
    black = part("AnodizedBlack")
    black.box(mount - .0825 * out - .0075 * Y + .0045 * Z,
              (.221, .015, .009), .002, 3, bevel=.001)
    tongue = []
    for y, w, z in ((-.010, .056, 0), (.002, .056, 0), (.013, .032, .001),
                    (.043, .015, .001), (.050, .012, .001)):
        tongue.append([mount + y * Y + a * w * X + (z + b) * Z
                       for a, b in ((-.5, .004), (.5, .004), (.5, 0), (-.5, 0))])
    black.loft(tongue)
    part("Alloy").bar(mount - .001 * Z, mount + .001 * Z, .0085, 16)
    part("BlackGloss", "VisorHinges").bar(mount + .015 * Y - .002 * Z,
                                          mount + .015 * Y + .002 * Z, .0036, 12)
    pivot = .3555 * out + .253 * Y + .6045 * Z
    black.bar(pivot, pivot + .016 * Z, .006, 14)
    black.box(pivot - .004 * out, (.028, .019, .018), .004, 3, bevel=.002)
    part("Chrome").bar(pivot - .0095 * Y, pivot - .010 * Y, .003, 12)
    u = unit(X - side * .030 * Y)
    axes = (u, np.cross(Z, u), Z)
    bar = pivot - side * .132 * u
    black.box(bar, (.250, .013, .015), .004, 3, axes, .002)
    part("BluedSteel").box(bar - .007 * Y, (.176, .002, .004), .0018, 2, axes)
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
        down = unit(.158 * np.cross(Z, u) - .0715 * Z)
        pane = [(0, 0), (.249, 0), (.255, .005), (.255, .168), (.250, .173),
                (.074, .173), (.068, .172), (-.004, .120), (-.006, .114), (-.006, .006)]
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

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
    for y in np.linspace(STATIONS[0, 0], STATIONS[-1, 0], 115):
        crown, width = (np.interp(y, STATIONS[:, 0], c) for c in STATIONS[:, 1:].T)
        x = np.linspace(-width, width, 85)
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
        top = np.column_stack([x, np.full_like(x, y), crown + .006 - fall])
        bottom = np.column_stack([x, np.full_like(x, y), ceiling - .024])
        loops.append(np.vstack((top, bottom[::-1])))
    part("Liner", "Headliner").brow(loops, hard_sides=True)


def console(part):
    # The spine follows the roof. Build *all* fittings on the same tangent.
    along = unit(Y + .120 * Z)
    down = np.cross(along, X)
    axes = (X, -down, -along)

    def face(y):
        return np.array([0, y, .674 + .120 * y])

    part("Liner", "Console").box(face(-.135) - .018 * down, (.157, .036, .845), .053, 7, axes, .012)
    speaker = face(.181)
    part("WindowTaupe").revolve(speaker, down, [(-.002, .061), (.002, .060), (.003, .058),
                                               (.001, .054), (-.002, .054)], 56, True)
    part("Speaker").bar(speaker, speaker + .001 * down, .056, 64)
    # Woven grille extends to the rolled rim.
    for offset in np.linspace(-.053, .053, 39):
        dx = np.sqrt(.055**2 - offset**2)
        p = speaker + .001 * down + offset * along
        part("Retainer").bar(p - dx * X, p + dx * X, .00044, 6)
    for y in (.046, -.082):
        p = face(y)
        part("AnodizedBlack", "LampRings").revolve(p, down, [
            (-.001, .036), (.005, .036), (.009, .033), (.011, .028),
            (.010, .024), (.007, .022), (-.001, .022)], 40, True)
        part("Brushed").revolve(p, down, [(0, .022), (.007, .022), (.006, .019), (0, .018)], 32, True)
        part("WhiteJewel").revolve(p, down, [(.0002, .020), (.005, .019), (.007, .009)], 32)
    for x in (-.034, .034):
        p = face(-.018) + x * X
        part("Retainer").bar(p, p + .002 * down, .0075, 18)
        part("Yoke", "LightSwitches").revolve(p, down, [(.001, .004), (.009, .004), (.010, .003)])
    for y in (.257, -.018, -.518):
        retaining_screw(part, face(y), down, .0036)
    # One overhead shroud guides both front belts.
    cover = face(-.238)
    part("DoorTrim", "BeltAnchor").box(cover + .009 * down, (.122, .029, .100), .035, 6, axes, .012)
    for side in (-1, 1):
        p = cover + side * .023 * X
        part("Retainer").box(p + .0235 * down, (.041, .002, .008), .003, 4, axes)
        retaining_screw(part, p + .031 * along + .023 * down, down, .003)


def visors(assembly, part):
    acrylic = assembly.group("Cabin/Lining", "cabin_glass")("VisorTint", "SunVisors")
    for side in (-1, 1):
        hinge = np.array([side * .389, .270, .645])
        pivot = hinge - .019 * Z
        part("AnodizedBlack").box(hinge - .125 * side * X + .013 * Z,
                                   (.271, .018, .016), .004, 4, bevel=.002)
        part("AnodizedBlack").bar(hinge + .025 * Z, pivot, .009, 16)
        part("AnodizedBlack").bar(pivot, pivot - side * .264 * X, .006, 16)
        part("Alloy").bar(hinge - .012 * Y, hinge - .019 * Y, .0055, 16)
        # Clamp to the post and liner. The lower outboard corner is clipped.
        part("DoorTrim").box(hinge + .041 * Z, (.051, .056, .071), .014, 5, bevel=.006)
        up = unit(.57 * Z - .82 * Y)
        pane = [(0, 0), (.259, 0), (.264, .005), (.264, .121), (.258, .128),
                (.058, .128), (.008, .090), (0, .081)]
        points = [pivot - x * side * X - z * up for x, z in pane]
        acrylic.cap(np.array(points[::side]))
        # Round black outlets above the door tops, behind the visors.
        p = np.array([side * .464, -.397, .512])
        axis = unit(-side * X - .35 * Z)
        part("Liner").bar(p - .030 * axis, p, .037, 24, tip=.028)
        part("AnodizedBlack").revolve(p, axis, [(0, .025), (.005, .024), (.009, .021),
                                               (.009, .018), (0, .017)], 32, True)
        part("Yoke").bar(p, p + .004 * axis, .018, 24)


def build(assembly, part):
    liner(part)
    console(part)
    visors(assembly, part)

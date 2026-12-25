"""Shared switch banks and fittings from the owner's 0393–0413 details."""

from contextlib import contextmanager

import numpy as np
from surfaces import X, Y, Z, knurl_grip, retaining_screw, rounded

FACE = .595
PATH = "Cabin/InstrumentPanel/Placards/"


@contextmanager
def inclined_fascia(assembly):
    """Rotate the lower bank, lettering and slides together about the throttle row.

    0411–13 locate the top and bottom flap fasteners at Y=611 and
    604 mm, 51 mm apart vertically. The grey sheet stays vertical.
    """
    start = {name: len(mesh.points) for name, mesh in assembly.meshes.items()}
    yield
    angle = np.arctan2(7.5, 51)
    along = Y * np.cos(angle) - Z * np.sin(angle)
    basis = np.array([X, along, np.cross(X, along)])
    origin = FACE * Y - .066 * Z
    offset = origin + .015 * Y - origin @ basis
    for name, mesh in assembly.meshes.items():
        first = start.get(name, 0)
        if first == len(mesh.points):
            continue
        for points, normals in zip(mesh.points[first:], mesh.normals[first:], strict=True):
            points[:] = points @ basis + offset
            normals[:] = normals @ basis
        material, role, joints, text = assembly.metadata[name]
        if joints:
            aligned = [(key, anchor @ basis + offset, axis @ basis, scale, slide)
                       for key, anchor, axis, scale, slide in joints]
            assembly.metadata[name] = material, role, aligned, text


def washer(part, x, z, radius=.0057, y=.6064):
    centre = np.array([x, y, z])
    # Frosted nylon with a countersunk steel head below the top rim.
    profile = [(0, 1.17), (.0012, 1.18), (.0021, 1.03), (.0021, .69),
               (.0008, .48), (0, .48)]
    part("Washer").revolve(centre, -Y, [(d, radius * r) for d, r in profile], 24, True)
    part("Alloy").revolve(centre, -Y, [(0, .41 * radius), (.00145, .57 * radius),
                                       (.0017, .52 * radius)], 16)
    for axis in (X + .4 * Z, Z - .4 * X):
        p = centre - .00170 * Y
        part("Retainer").bar(p - radius * .36 * axis, p + radius * .36 * axis, .00032, 6)


def label(assembly, name, text, x, z, w, h=.007, y=FACE - .00035):
    assembly.display(PATH + name, (x, y, z), w, h, text)


def usb(part, x, z):
    c = np.array([x, .6064, z])
    part("BlackGloss").bar(c, c - .004 * Y, .015)
    for i, w in enumerate((.010, .014)):
        p = c + (.004 - .008 * i) * Z - .004 * Y
        part("Brushed").box(p, (w + .002, .001, .006), .002)
        part("HardRubber").box(p - .0006 * Y, (w, .001, .0048), .0015)
        part("Blue").box(p - .0012 * Y, (w * .85, .0006, .0015), .0005)
    for u in (-1, 1):
        for v in (-1, 1):
            retaining_screw(part, c + .012 * (u * X + v * Z), -Y, .0014)


def fittings(assembly, part):
    # Black folded return and large nylon screw at the end of the two strips.
    part("Crackle", "LeftReturn").box((-.492, .611, .013), (.014, .018, .084),
                                       .005, 3, bevel=.003)
    part("Crackle", "LeftReturn").box((-.475, .614, .019), (.022, .012, .098), .004)
    washer(part, -.492, -.0068, y=.602)
    for x in (-.3698, -.2398, -.112, -.003, .180, .223, .237, .307, .380):
        washer(part, x, -.0208 if x < -.2 else -.021)
    for x in (-.328, -.229, -.113, .0, .180, .288, .377):
        washer(part, x, .291 if abs(x) < .32 else .283, .004)
    for x, z in ((-.464, .081), (.464, .174), (.465, .078), (-.0065, .180),
                 (-.0017, .085), (.181, .181), (.182, .0615), (.180, .046)):
        washer(part, x, z)
    # Leave the analogue bearing indicator and the shared column flanges clear.
    usb(part, -.046, .041)
    usb(part, .421, .047)
    c = np.array([.430, .605, .149])
    part("Blue").box(c, (.035, .004, .043), .002)
    part("BlackGloss").revolve(c, -Y, [(.002, .012), (.008, .012), (.012, .010)])
    part("HardRubber").box(c - .013 * Y, (.008, .006, .022), .003)
    c = np.array([.430, .605, .095])
    part("AnodizedBlack").box(c, (.038, .006, .027), .002)
    part("Chrome").bar(c - .006 * X, c - .006 * X - .012 * Y + .004 * Z, .0023)
    part("RedJewel").bar(c + .009 * X, c + .009 * X - .005 * Y, .0024)
    label(assembly, "BeaconRemote", "ELT", .430, .104, .013, .005, .6015)


def rocker(part, x, z, w, h, paint):
    part("BlackGloss").box((x, .594, z), (w + .0036, .009, h + .005), .002, 3)
    angle = np.deg2rad(13)
    y = np.cos(angle) * Y - np.sin(angle) * Z
    up = np.sin(angle) * Y + np.cos(angle) * Z
    p = np.array([x, .585, z])
    part(paint).box(p, (w, .017, h), .002, 3, (X, y, up), .001)
    for dz in np.linspace(-h * .38, h * .38, 11):
        q = p + dz * up - .0084 * y
        part(paint).bar(q - .44 * w * X, q + .44 * w * X, .00043, 6)


def ignition(assembly, part):
    p = np.array([-.448, FACE, -.076])
    part("HardRubber").bar(p, p - .001 * Y, .0265, 48)
    part("Alloy").bar(p - .001 * Y, p - .004 * Y, .0155, 6)
    knurl_grip(part("Alloy", "Knurls"), p - .004 * Y, -Y, .0137, .009, teeth=34, rows=4)
    part("Brushed").revolve(p, -Y, [(.0125, .0136), (.014, .012), (.014, .0095),
                                    (.013, .009), (.0125, .009)], 36, True)
    part("Retainer").bar(p - .012 * Y, p - .0131 * Y, .0092, 28)
    part("Alloy").bar(p - .013 * Y, p - .0143 * Y, .0082, 28)
    part("HardRubber").box(p - .0145 * Y, (.002, .0006, .011), .0007)
    for text, angle in zip(("OFF", "R", "L", "BOTH", "START"), (165, 127, 97, 64, 17)):
        a = np.radians(angle)
        radial = np.cos(a) * X + np.sin(a) * Z
        along = np.sin(a) * X - np.cos(a) * Z
        key = PATH + "Ignition" + text
        assembly.display(key, np.zeros(3), .0031 * len(text) + .001, .005, text)
        points = assembly.meshes[key].points[0]
        points[:] = p - .0013 * Y + .021 * radial + np.outer(points[:, 0], along) + np.outer(points[:, 2], radial)


def switches(assembly, part):
    ignition(assembly, part)
    for x in (-.405, -.394):
        rocker(part, x, -.075, .0105, .029, "Orange")
    label(assembly, "Master", "MASTER", -.400, -.0525, .027, .006)
    label(assembly, "Battery", "ALT  BAT", -.400, -.098, .031)
    label(assembly, "MasterOn", "ON", -.420, -.067, .012)
    names = ("FLAP", "INST", "AVN\nBUS 1", "AVN\nBUS 2", "TURN\nCOORD",
             "INST\nLTS", "G5", "ALT\nFLD", "WARN", "ELT")
    for i, (text, amps) in enumerate(zip(names, ("10", "5", "15", "15", "5", "5", "5", "5", "5", "1"))):
        x = -.3762 + i * .0207 + (.0205 if i > 6 else 0)
        p = np.array([x, FACE, -.05545 - i * .00011])
        part("Retainer").bar(p, p - .005 * Y, .0077, 12)
        length = .0142 if i == 6 else .0098
        part("Yoke" if i == 6 else "Ivory").bar(p - .004 * Y, p - length * Y, .0058)
        key = PATH + f"Breaker{i}"
        assembly.display(key, p - (length + .0002) * Y, .006, .005, amps)
        if i != 6:
            assembly.metadata[key] = "Ivory", "display_surface", (), amps
        if text:
            label(assembly, f"Bus{i}", text, x, -.042, .0165, .006 if i < 2 else .010)
    label(assembly, "Lights", "LIGHTS", -.313, -.073, .03, .0055)
    for i, text in enumerate(("FUEL\nPUMP", "BCN", "LAND", "TAXI", "NAV", "STROBE", "PITOT\nHEAT")):
        x = -.3762 + .02064 * i
        p = np.array([x, FACE, -.0956 - .00015 * i])
        part("Chrome").bar(p, p - .005 * Y, .008, 6)
        part("Retainer").bar(p - .004 * Y, p - .008 * Y, .0055)
        tip = p - .028 * Y - .006 * Z
        part("Brushed").bar(p - .008 * Y, tip, .0022, 12, tip=.0036)
        part("Chrome").bar(tip, tip - .001 * Y, .0034, 12, tip=.0029)
        label(assembly, f"Light{i}", text, x, -.083, .020, .009)
        label(assembly, f"Off{i}", "OFF", x, -.111, .011, .005)
    rocker(part, -.231, -.079, .019, .033, "Ivory")
    label(assembly, "Avionics", "AVIONICS", -.231, -.052, .025, .005)
    label(assembly, "AvionicsMaster", "MASTER", -.231, -.103, .023, .005)
    for i, text in enumerate(("A/P", "A/P TRIM", "")):
        p = np.array([-.211 + .0205 * i, FACE, -.097])
        part("Red" if i < 2 else "Retainer").bar(p, p - .008 * Y, .008)
        part("HardRubber").bar(p - .008 * Y, p - .010 * Y, .0055)
        if text:
            label(assembly, f"AP{i}", text, p[0], -.084, .020, .006)
        assembly.display(PATH + f"APRating{i}", p - .0102 * Y, .006, .005, ("5", "1", "1")[i])


def utility(assembly, part):
    knobs = (
        (-.0535, -.066, "RADIO LT\nPANEL LT"),
        (-.053, -.113, "GLARESHIELD LT\nPEDESTAL LT"),
        (.282, -.0422, "CABIN HT"),
        (.280, -.0837, "CABIN AIR"),
    )
    for i, (x, z, text) in enumerate(knobs):
        p = np.array([x, FACE, z])
        part("Brushed").bar(p, p - .006 * Y, .010, 6)
        tip = p - (.017, .018, .0205, .032)[i] * Y
        part("Chrome").bar(p, tip, .0032)
        part("BlackGloss").revolve(tip, -Y, [(-.004, .013), (0, .015), (.003, .015),
                                            (.006, .011), (.012, .010), (.013, .009)])
        part("Alloy").revolve(tip, -Y, [(.012, .0077), (.015, .0077), (.016, .0065)])
        if i < 2:
            label(assembly, f"Dimmer{i}", text, x, z + .020, .042, .010)
        else:
            # Stacked, flush-left legends behind the shafts in 0396.
            for row, line in enumerate((text, "PULL", "ON")):
                width = (.018 if i == 2 else .020, .0105, .006)[row]
                name = f"Vents{i}" + ("", "Pull", "On")[row]
                label(assembly, name, line, x - (.039 if i == 2 else .030) + width / 2,
                      z + .006 - row * .0042, width, .005)
    part("Brushed").revolve((-.099, FACE, -.0975), -Y, [(0, .006),
                             (.0012, .006), (.0021, .0045), (.0024, .0035)])
    part("BluedSteel").bar((-.099, .593, -.0975), (-.099, .5915, -.0975), .0034)
    label(assembly, "GoAround", "GO\nAROUND", -.099, -.112, .022, .012)
    part("Chrome").bar((.034, FACE, -.112), (.034, .583, -.112), .003)
    part("Orange").bar((.034, .586, -.112), (.034, .574, -.112), .009)
    part("Nylon").bar((.034, .574, -.112), (.034, .573, -.112), .005)
    label(assembly, "Alternate", "ALT\nSTATIC AIR\nPULL ON", .002, -.112, .030, .017)
    label(assembly, "Speed", "MANEUVERING SPEED - 105 KIAS", -.059, -.037, .096, .007)
    label(assembly, "Power", "THROTTLE\nPUSH\nOPEN", -.022, -.066, .020, .016)
    label(assembly, "Mixture", "MIX\nPULL\nLEAN", .041, -.066, .015, .016)
    starter = "PROTECT YOUR STARTER\nDO NOT CRANK STARTER\nFOR MORE THAN\n10 SECONDS"
    label(assembly, "Starter", starter, .115, -.072, .064, .041)


def glovebox(part, angle=0.):
    """0395–96 shut, 0398 and 0409 open. Rotate the lid and its catch about the piano hinge."""
    # Reveal and folded liner behind the opening in the inclined fascia.
    shell = part("DoorTrim", "Glovebox")
    shell.box((.3805, .675, -.071), (.165, .003, .075), .004)
    for x in (.298, .463):
        shell.box((x, .635, -.071), (.003, .080, .075))
    for z in (-.035, -.106):
        shell.box((.3805, .635, z), (.165, .080, .003))
    for x in (.301, .460):
        part("Retainer").box((x, .604, -.073), (.006, .018, .064), .002)
        for z in (-.051, -.091):
            retaining_screw(part, np.array([x, .595, z]), radius=.0024)

    hinge = np.array([.3835, .590, -.1048])
    through = Y * np.cos(angle) + Z * np.sin(angle)
    up = np.cross(X, through)
    axes = (X, through, up)
    part("Crackle", "Lid").box(hinge + .0355 * up - .0025 * X, (.164, .0025, .071),
                               .003, 4, axes, .0008)
    for j in range(7):
        a = hinge + (.020 * j - .070) * X + .002 * Y
        part("BluedSteel").bar(a, a + .0196 * X, .0021)
    lock = hinge + .0523 * up
    part("BlackGloss").bar(lock - .003 * through, lock, .009, 24)
    part("BlackGloss").box(lock - .005 * through, (.008, .007, .016), .0025, 4, axes, .002)
    part("Alloy").bar(lock, lock + .002 * through, .009, 24)
    part("BlackGloss").bar(lock + .002 * through, lock + .021 * through, .0038, 16)
    part("BlackGloss").sweep([lock + .020 * through, lock + .022 * through + .009 * X,
                              lock + .017 * through + .015 * X, lock + .017 * through + .021 * X],
                             .0026, up, 10)


def lower_panel(assembly, part):
    panel = part("Crackle")
    panel.box((-.0835, .612, -.079), (.761, .034, .105), .004, 4, bevel=.002)
    panel.box((.3805, .612, -.030), (.167, .034, .007), .002)
    panel.box((.3805, .612, -.120), (.167, .034, .023), .002)
    glovebox(part)
    part("Crackle").box((.008, .612, -.127), (.198, .034, .036), .012, 5, bevel=.002)
    # Padded lower returns step forward beside the pedestal (0396, 0410).
    for side, edge in ((-1, -.079), (1, .120)):
        loops = []
        for span, setback in ((.46, 0), (.35, 0), (abs(edge) + .045, 0),
                              (abs(edge) + .017, .008), (abs(edge), .019)):
            u, v = rounded(.056 - setback, .023, .010, 6).T
            loops.append([side * span, .601 + setback / 2, -.138] +
                         np.outer(u, Y) - side * np.outer(v, Z))
        part("Crackle", "PaddedLip").loft(loops)
    part("Crackle", "EdgeStrip").sweep(
        [(.463, .601, .036), (.463, .600, -.113), (.466, .599, -.133),
         (.465, .598, -.143), (.460, .598, -.148), (.454, .598, -.149)],
        1., Y, section=rounded(.026, .010, .004, 3))
    part("BluedSteel", "ReturnBracket").box((.456, .588, -.133), (.022, .024, .020), .006, 3, bevel=.003)
    retaining_screw(part, np.array([.456, .576, -.133]), radius=.0032)
    # Hanging brake grip and its two bracket legs.
    for x in (-.333, -.220):
        part("BluedSteel").bar((x, .608, -.143), (x, .573, -.174), .005)
    part("Scuffed", "ParkingBrake").box((-.276, .569, -.176), (.142, .034, .026), .005, 4, bevel=.004)
    for x in (-.468, -.425, -.231, -.124):
        for z in (-.037, -.118):
            retaining_screw(part, np.array([x, FACE, z]), radius=.0036)
    for x in (.0184, .049):
        retaining_screw(part, np.array([x, FACE, -.112]), radius=.004)
    for z in (-.052, -.092):
        part("Ivory").box((.115, FACE - .0006, z), (.064, .0003, .0007))
    for x in (.0835, .1465):
        part("Ivory").box((x, FACE - .0006, -.072), (.0007, .0003, .040))
    switches(assembly, part)
    utility(assembly, part)

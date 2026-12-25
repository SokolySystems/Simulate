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


def bank_face(z):
    """Depth of the tilted switch strip in lower fascia axes, measured in 0408 and 0410."""
    return .58955 + .047 * (z + .085)


def bank_text(assembly, name, text, x, z, width, height):
    label(assembly, name, text, x, z, width, height)
    points = assembly.meshes[PATH + name].points[0]
    points[:, 1] = bank_face(points[:, 2])


def switches(assembly, part):
    ignition(assembly, part)
    for x in (-.405, -.394):
        rocker(part, x, -.075, .0105, .029, "Orange")
    label(assembly, "Master", "MASTER", -.400, -.0525, .027, .006)
    label(assembly, "Battery", "ALT  BAT", -.400, -.098, .031)
    label(assembly, "MasterOn", "ON", -.420, -.067, .012)
    # Match the label plane separately from the ends of the switches.
    # The printed strip projects 4 mm at the top and 7 mm at the foot.
    up = (Z + .047 * Y) / np.hypot(1., .047)
    part("Crackle", "SwitchStrip").box((-.2725, bank_face(-.076) + .0045, -.076),
                                       (.228, .008, .089), .003, 3, (X, np.cross(up, X), up), .001)
    names = ("FLAP", "INST", "AVN\nBUS 1", "AVN\nBUS 2", "TURN\nCOORD",
             "INST\nLTS", "G5", "ALT\nFLD", "WARN", "ELT")
    for i, (text, amps) in enumerate(zip(names, ("10", "5", "15", "15", "5", "5", "5", "5", "5", "1"))):
        x = -.3762 + i * .0207 + (.0205 if i > 6 else 0)
        p = np.array([x, FACE, -.05545 - i * .00011])
        part("Retainer").bar(p, p - .006 * Y, .0077, 12)
        length = .0142 if i == 6 else .0098
        part("Yoke" if i == 6 else "Ivory").bar(p - .004 * Y, p - length * Y, .0058)
        key = PATH + f"Breaker{i}"
        assembly.display(key, p - (length + .0002) * Y, .006, .005, amps)
        if i != 6:
            assembly.metadata[key] = "Ivory", "display_surface", (), amps
        if text:
            title_x = -.3148 + .02053 * (i - 3) + (.020 if i > 6 else 0.)
            title_x -= .001 if i == 2 else 0.
            height = -.04408 if i < 2 else -.04208
            bank_text(assembly, f"Bus{i}", text, title_x, height, .017,
                      .0059 if i < 2 or i == 6 or i > 7 else .0109)
            assembly.uvs[PATH + f"Bus{i}"] = [(.053, 1), (.947, 1), (.947, 0), (.053, 0)]
    bank_text(assembly, "Lights", "LIGHTS", -.31467, -.0787, .021, .0058)
    for i, text in enumerate(("FUEL\nPUMP", "BCN", "LAND", "TAXI", "NAV", "STROBE", "PITOT\nHEAT")):
        x = -.3762 + .02064 * i
        p = np.array([x, FACE, -.0956 - .00015 * i])
        part("Chrome").bar(p, p - .0076 * Y, .008, 6)
        part("Retainer").bar(p - .004 * Y, p - .008 * Y, .0055)
        tip = p - .028 * Y - .006 * Z
        part("Brushed").bar(p - .008 * Y, tip, .0022, 12, tip=.0036)
        part("Chrome").bar(tip, tip - .001 * Y, .0034, 12, tip=.0029)
        mark = -.31539 + .02003 * (i - 3) + (.00055 if i == 2 else 0.)
        paired = i in (0, 6)
        bank_text(assembly, f"Light{i}", text, mark, -.08198 if paired else -.08495,
                  .018, .0108 if paired else .0058)
        bank_text(assembly, f"Off{i}", "OFF", mark, -.1117, .011, .0056)
    for x in (-.343, -.286):
        part("Ivory").box((x, .58985, -.0787), (.036, .0002, .0005))
    for x in (-.361, -.268):
        part("Ivory").box((x, .58975, -.0802), (.0005, .0002, .0035))
    bank_text(assembly, "PumpOn", "ON", -.376, -.066, .011, .006)
    bank_text(assembly, "AvionicsOn", "ON", -.2468, -.064, .009, .005)
    rocker(part, -.231, -.079, .019, .033, "Ivory")
    bank_text(assembly, "Avionics", "AVIONICS", -.231, -.052, .025, .005)
    bank_text(assembly, "AvionicsMaster", "MASTER", -.231, -.103, .023, .005)
    for i, text in enumerate(("A/P", "A/P TRIM", "")):
        p = np.array([-.211 + .0205 * i, FACE, -.097])
        part("Red" if i < 2 else "Retainer").bar(p, p - .008 * Y, .008)
        part("HardRubber").bar(p - .008 * Y, p - .010 * Y, .0055)
        if text:
            bank_text(assembly, f"AP{i}", text, p[0], -.084, .020, .006)
        assembly.display(PATH + f"APRating{i}", p - .0102 * Y, .006, .005, ("5", "1", "1")[i])


def utility(assembly, part):
    knobs = (
        (-.0535, -.066, None),
        (-.053, -.113, None),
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
            label(assembly, f"Bright{i}", "B\nR\nT", x - .018, z - .0014, .004, .014)
            for sign in (-1, 1):
                end = np.array([x - .014, .5944, z + .010 * sign])
                part("Ivory").bar(end, end + .003 * X + .003 * sign * Z, .00025, 6)
        else:
            # Stacked, flush-left legends behind the shafts in 0396.
            for row, (suffix, (cx, cz, width, words)) in enumerate(zip(("", "Pull", "On"), (
                ((261.4, -36.4, 20.9, text), (256.7, -40.6, 11.4, "PULL"),
                 (254.2, -44.8, 6.4, "ON")) if i == 2 else
                ((262.5, -74.5, 22.6, text), (256.9, -78.7, 11.2, "PULL"),
                 (254.6, -82.9, 6.4, "ON"))
            ), strict=True)):
                legend(assembly, f"Vents{i}" + suffix, words, cx, cz, width, 4.0, horizontal=(.205, .192, .224)[row])
    part("Brushed").revolve((-.099, FACE, -.0975), -Y, [(0, .006),
                             (.0012, .006), (.0021, .0045), (.0024, .0035)])
    part("BluedSteel").bar((-.099, .593, -.0975), (-.099, .5915, -.0975), .0034)
    label(assembly, "GoAround", "GO\nAROUND", -.0994, -.113, .021, .0106)
    part("Chrome").bar((.034, FACE, -.112), (.034, .583, -.112), .003)
    part("Orange").bar((.034, .586, -.112), (.034, .574, -.112), .009)
    part("Nylon").bar((.034, .574, -.112), (.034, .573, -.112), .005)
    power_legends(assembly)
    starter_plate(assembly, part)


def power_legends(assembly):
    """Left edges and baselines on the fascia in the rectified 0407 and 0411 views."""
    label(assembly, "Speed", "MANEUVERING SPEED - 105 KIAS", -.0602, -.0374, .069, .0064)
    label(assembly, "Dimmer0", "RADIO LT\nPANEL LT", -.05515, -.04923, .0235, .01035)
    for name, x, top, step, lines in (
        ("Dimmer1", -75, -92, 4.4, (("GLARESHIELD LT", 38.6, .154), ("PEDESTAL LT", 30.5, .147))),
        ("Alternate", -26.5, -109.6, 4.25, (("ALT", 8., .138), ("STATIC AIR", 25., .088),
                                            ("PULL ON", 19.5, .145))),
        ("Power", -24.75, -62.8, 4.42, (("THROTTLE", 22., .15), ("PUSH", 12., .17),
                                         ("OPEN", 12., .17))),
        ("Mixture", 32.8, -62.9, 4.43, (("MIX", 8., .137), ("PULL", 10.4, .116),
                                          ("LEAN", 11.6, .165))),
    ):
        for i, (words, width, margin) in enumerate(lines):
            key = name + (str(i) if i else "")
            legend(assembly, key, words, x + width / 2, top - step * i, width + 2, 4.18,
                   horizontal=margin)


def legend(assembly, name, words, x, z, width, height, y=.59465, inset=.13, horizontal=.025):
    """Single line in millimetres. Trim the atlas margin independently of the plate."""
    label(assembly, name, words, .001 * x, .001 * z, .001 * width, .001 * height, y)
    u = horizontal
    assembly.uvs[PATH + name] = [(u, 1 - inset), (1 - u, 1 - inset), (1 - u, inset), (u, inset)]


def starter_plate(assembly, part):
    """0396 and 0409. The safety plate has nine lines in three sizes."""
    part("HardRubber").box((.1135, .5946, -.070), (.063, .0006, .042))
    # The panel face is capitals only. Draw the two exclamation points
    # as separate strokes and omit the supplier's name.
    for i, (txt, z, width, height) in enumerate((
        ("PROTECT YOUR STARTER", -55, 54, 4.9),
        ("THIS AIRCRAFT IS EQUIPPED WITH A", -61.6, 39., 2.58),
        ("HIGH PERFORMANCE STARTER.", -64.45, 35., 2.58),
        ("DO NOT CRANK STARTER", -68.45, 54.8, 4.1),
        ("FOR MORE THAN", -72.85, 37.2, 4.1),
        ("10 SECONDS", -77.15, 26.8, 4.1),
        ("ALLOW 20 SECONDS TO COOL DOWN", -80.95, 39., 2.55),
        ("BETWEEN ATTEMPTS. REPEAT UP TO 6 TIMES.", -84.0, 49., 2.55),
        ("THEN LET STARTER COOL FOR 30 MINUTES.", -87.05, 47., 2.55),
    )):
        cx = 113.15
        if i in (0, 5):
            cx -= .6
            mark = np.array([.001 * (cx + width / 2 + .65), .59385, .001 * z])
            part("Ivory").box(mark + .00055 * Z, (.00055, .00016, .00215))
            part("Ivory").box(mark - .00124 * Z, (.00055, .00016, .00055))
        legend(assembly, "Starter" + (str(i) if i else ""), txt, cx, z, width, height, .5941,
               inset=(.076 if i == 0 else .13),
               horizontal=(.095, .083, .10, .177, .194, .174, .083, .078, .085)[i])
    for z, w, h in ((-.070, .0618, .040), (-.0551, .059, .0078)):
        for sign in (-1, 1):
            part("Ivory").box((.1135, .5939, z + sign * h / 2), (w, .00025, .0005))
            part("Ivory").box((.1135 + sign * w / 2, .5939, z), (.0005, .00025, h))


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
    switches(assembly, part)
    utility(assembly, part)

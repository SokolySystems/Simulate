"""Shared switch banks and fittings from the owner's 0393–0413 details."""

import numpy as np
from surfaces import X, Y, Z, knurl_grip, retaining_screw

FACE = .595
PATH = "Cabin/InstrumentPanel/Placards/"


def washer(part, x, z, radius=.0057):
    centre = np.array([x, .6064, z])
    part("Nylon").revolve(centre, -Y, [(0, radius * 1.19), (.001, radius * 1.19), (.002, radius)])
    part("Fasteners").bar(centre - .002 * Y, centre - .0026 * Y, radius * .57)
    for axis in (X + .4 * Z, Z - .4 * X):
        p = centre - .00265 * Y
        part("Retainer").bar(p - radius * .35 * axis, p + radius * .35 * axis, .00032, 6)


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
    for x in (-.349, -.111, .191, .235, .335, .447):
        washer(part, x, -.019)
    for x in (-.328, -.229, -.113, .0, .19, .288, .377):
        washer(part, x, .291 if abs(x) < .32 else .283, .004)
    for x, z in ((-.464, .081), (.464, .174), (.465, .078), (.177, .131), (.177, .046), (.177, .028)):
        washer(part, x, z)
    # Leave the analogue bearing indicator and the shared column flanges clear.
    usb(part, -.088, -.009)
    usb(part, .430, .058)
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
    part("BlackGloss").box((x, .594, z), (w + .004, .009, h + .005), .002, 3)
    angle = np.deg2rad(13)
    y = np.cos(angle) * Y - np.sin(angle) * Z
    up = np.sin(angle) * Y + np.cos(angle) * Z
    p = np.array([x, .585, z])
    part(paint).box(p, (w, .017, h), .002, 3, (X, y, up), .001)
    for dz in np.linspace(-h * .38, h * .38, 11):
        q = p + dz * up - .0084 * y
        part(paint).bar(q - .44 * w * X, q + .44 * w * X, .00043, 6)


def ignition(assembly, part):
    p = np.array([-.437, FACE, -.082])
    part("HardRubber").bar(p, p - .001 * Y, .0265, 40)
    part("Brushed").bar(p - .001 * Y, p - .008 * Y, .019, 6)
    knurl_grip(part("Chrome"), p - .008 * Y, -Y, .015, .009, rows=3)
    part("Brushed").bar(p - .017 * Y, p - .019 * Y, .012)
    part("HardRubber").box(p - .0193 * Y, (.002, .001, .012))
    for text, angle in zip(("OFF", "R", "L", "BOTH", "START"), (165, 125, 94, 60, 18)):
        x, _, z = p + .023 * (np.cos(np.radians(angle)) * X + np.sin(np.radians(angle)) * Z)
        label(assembly, "Ignition" + text, text, x, z, .003 * len(text) + .001, .0045, .5935)


def switches(assembly, part):
    ignition(assembly, part)
    for x in (-.402, -.384):
        rocker(part, x, -.086, .014, .035, "Orange")
    label(assembly, "Master", "MASTER", -.393, -.059, .038)
    label(assembly, "Battery", "ALT  BAT", -.393, -.113, .038)
    label(assembly, "MasterOn", "ON", -.420, -.057, .012)
    names = ("FLAP", "INST", "AVN\nBUS 1", "AVN\nBUS 2", "TURN\nCOORD",
             "INST\nLTS", "", "ALT\nFLD", "WARN", "ELT")
    for i, (text, amps) in enumerate(zip(names, ("10", "5", "15", "15", "5", "5", "5", "5", "5", "1"))):
        x = -.361 + i * .022 + (.022 if i > 6 else 0)
        p = np.array([x, FACE, -.065])
        part("Retainer").bar(p, p - .005 * Y, .0077, 12)
        part("Yoke" if i == 6 else "Ivory").bar(p - .004 * Y, p - .011 * Y, .0058)
        key = PATH + f"Breaker{i}"
        assembly.display(key, p - .0112 * Y, .006, .005, amps)
        if i != 6:
            assembly.metadata[key] = "Ivory", "display_surface", (), amps
        if text:
            label(assembly, f"Bus{i}", text, x, -.046, .019, .011)
    label(assembly, "Lights", "LIGHTS", -.296, -.078, .03, .0055)
    for i, text in enumerate(("FUEL\nPUMP", "BCN", "LAND", "TAXI", "NAV", "STROBE", "PITOT\nHEAT")):
        x = -.361 + .022 * i
        p = np.array([x, FACE, -.103])
        part("Chrome").bar(p, p - .005 * Y, .008, 6)
        part("Retainer").bar(p - .004 * Y, p - .009 * Y, .0055)
        tip = p - .028 * Y - .006 * Z
        part("Brushed").bar(p - .008 * Y, tip, .0022, 12, tip=.0036)
        part("Chrome").bar(tip, tip - .001 * Y, .0034, 12, tip=.0029)
        label(assembly, f"Light{i}", text, x, -.089, .020, .009)
        label(assembly, f"Off{i}", "OFF", x, -.117, .011, .005)
    rocker(part, -.207, -.096, .018, .032, "Ivory")
    label(assembly, "Avionics", "AVIONICS", -.207, -.077, .025, .005)
    label(assembly, "AvionicsMaster", "MASTER", -.207, -.119, .023, .005)
    for i, text in enumerate(("A/P", "A/P TRIM", "")):
        p = np.array([-.182 + .022 * i, FACE, -.104])
        part("Red" if i < 2 else "Retainer").bar(p, p - .008 * Y, .008)
        part("HardRubber").bar(p - .008 * Y, p - .010 * Y, .0055)
        if text:
            label(assembly, f"AP{i}", text, p[0], -.089, .020, .006)
        assembly.display(PATH + f"APRating{i}", p - .0102 * Y, .006, .005, ("5", "1", "1")[i])


def utility(assembly, part):
    knobs = (
        (-.026, -.067, "RADIO LT\nPANEL LT"),
        (-.026, -.116, "GLARESHIELD LT\nPEDESTAL LT"),
        (.284, -.055, "CABIN HT\nPULL ON"),
        (.284, -.100, "CABIN AIR\nPULL ON"),
    )
    for i, (x, z, text) in enumerate(knobs):
        p = np.array([x, FACE, z])
        part("Brushed").bar(p, p - .006 * Y, .010, 6)
        part("Chrome").bar(p, p - .024 * Y, .0032)
        tip = p - (.012 if i < 2 else .025) * Y
        knurl_grip(part("BlackGloss"), tip, -Y, .012, .014, teeth=24, rows=2)
        part("Nylon").bar(tip - .014 * Y, tip - .015 * Y, .0078)
        if i < 2:
            label(assembly, f"Dimmer{i}", text, x, z + .020, .042, .010)
        else:
            label(assembly, f"Vents{i}", text, x - .030, z, .028, .013)
    part("Retainer").bar((-.067, FACE, -.106), (-.067, .590, -.106), .006)
    part("Nylon").bar((-.067, .590, -.106), (-.067, .587, -.106), .004)
    label(assembly, "GoAround", "GO\nAROUND", -.067, -.119, .021, .010)
    part("Chrome").bar((.063, FACE, -.116), (.063, .569, -.116), .003)
    part("Orange").bar((.063, .578, -.116), (.063, .563, -.116), .009)
    part("Nylon").bar((.063, .563, -.116), (.063, .562, -.116), .005)
    label(assembly, "Alternate", "ALT\nSTATIC AIR\nPULL ON", .023, -.117, .030, .017)
    label(assembly, "Speed", "MANEUVERING SPEED - 105 KIAS", -.045, -.033, .088, .007)
    label(assembly, "Power", "THROTTLE\nPUSH\nOPEN", .007, -.069, .023, .016)
    label(assembly, "Mixture", "MIX\nPULL\nLEAN", .070, -.070, .015, .016)
    starter = "PROTECT YOUR STARTER\nDO NOT CRANK STARTER\nFOR MORE THAN\n10 SECONDS"
    label(assembly, "Starter", starter, .141, -.067, .052, .037)
    part("HardRubber").box((.381, .594, -.075), (.144, .006, .079), .004)
    part("Crackle").box((.381, .591, -.075), (.141, .004, .075), .003, 3, bevel=.001)
    part("Chrome").bar((.381, .589, -.054), (.381, .584, -.054), .007, 8)
    part("BlackGloss").box((.381, .583, -.054), (.004, .005, .012), .001)


def lower_panel(assembly, part):
    fittings(assembly, part)
    part("Crackle").box((0, .612, -.079), (.928, .034, .105), .006, 4, bevel=.002)
    part("Crackle").box((.033, .612, -.127), (.185, .034, .036), .012, 5, bevel=.002)
    part("Vinyl").box((0, .601, -.133), (.923, .047, .017), .007, 5, bevel=.006)
    for x in (-.451, -.374, -.208, -.100):
        for z in (-.037, -.122):
            retaining_screw(part, np.array([x, FACE, z]), radius=.0036)
    switches(assembly, part)
    utility(assembly, part)

"""N642SP panel. Unit coordinates are metres from the mounting plane, -Y toward the pilot."""

import numpy as np
import panel
import panel_sheet
from pxr import Gf, UsdGeom
from surfaces import X, Y, Z, knurl_grip, retaining_screw, rounded

MM = 0.001
# Assumed projection of bezel and then the two grip stages, including their collars.
BEZEL = 0.010
KNOB = 0.020
AVIONICS = panel.FASCIA + "/Avionics/"


def frame(mesh, centre, width, height, radius, window, offset, depth, bevel, x=0):
    """Rolled outside edge and splayed inner lip, with flat front and rear lands."""
    def ring(w, h, r, projection, shift=0):
        u, v = rounded(w, h, r, 6).T
        return centre - projection * Y + np.outer(u, X) + np.outer(v + shift, Z)

    outer = [ring(width, height, radius, 0)]
    for angle in np.linspace(0, np.pi / 2, 6):
        s = bevel * (1 - np.cos(angle))
        p = depth - bevel * (1 - np.sin(angle))
        outer.append(ring(width - 2 * s, height - 2 * s, radius - s, p))
    w, h = window
    r = min(0.003, h * 0.3)
    lip = ((bevel, depth), (0.25 * bevel, depth - 0.5 * bevel), (0, depth - bevel), (0, 0))
    inner = [x * X + ring(w + 2 * d, h + 2 * d, r + d, y, offset) for d, y in lip]
    mesh.loft(outer, caps=False)
    mesh.loft([outer[-1], inner[0]], caps=False)
    mesh.loft(inner, caps=False)
    mesh.loft([inner[-1], outer[0]], caps=False)


def display(assembly, path, unit, width, height):
    """The four lit corners carry just the plate UVs. Glass and border are separate parts."""
    w, h = np.array(unit["lit_mm"]) * MM
    z = height / 2 - unit["lit_top_mm"] * MM - h / 2
    part = assembly.group(path)
    x = unit.get("lit_x_mm", 0) * MM
    centre = x * X + z * Z
    window = (w + 0.004, h + 0.004)
    main = path.endswith("MainDisplay")
    frame(part("AnodizedBlack", "Bezel"), np.zeros(3), width, height,
          .006 if main else .002, window, z, BEZEL, .0016 if main else .00085, x)
    part("DisplayOff", "Mask").box(centre - .0034 * Y, (w + .005, .0068, h + .005), .002, 5)
    assembly.group(path, "display_surface")("DarkLCD", "Screen").plate(centre - .007 * Y, w, h)
    assembly.group(path, "cabin_glass")("BlackGlass", "CoverGlass").plate(centre - .008 * Y, *window)


def control(assembly, path, origin, material="Yoke"):
    """A translating key or rotating grip owns its geometry in its own local frame."""
    assembly.origins[path] = origin
    parent, name = path.rsplit("/", 1)
    return assembly.group(parent)(material, name)


def key(assembly, path, name, centre, width=0.016, height=0.010, label=None):
    assembly.group(path)("Blue" if name == "Level" else "HardRubber",
                         "LevelFrame" if name == "Level" else "KeySurrounds").box(
        centre, (width + 0.002, 0.0016, height + 0.002), 0.0024, 4, bevel=0.0006
    )
    if label:
        assembly.display(path + "/Keys/" + name + "/Legend", -.0037 * Y, width * .84, height * .66, label)
    button = control(assembly, path + "/Keys/" + name, centre)
    button.box(-0.0018 * Y, (width, 0.0036, height), 0.0019, 4, bevel=0.0009)


def encoder(assembly, path, name, centre, double=False, scale=1.0):
    """Concentric, independently rotatable grips. Axis is local Y."""
    base = path + "/" + name
    collar = assembly.group(path)("Retainer", "KnobSeats")
    collar.bar(centre, centre - 0.001 * Y, scale * (0.010 if double else 0.008), 32)
    if double:
        outer = control(assembly, base + "/Outer", centre, "HardRubber")
        knurl_grip(outer, -0.001 * Y, -Y, .009 * scale, 0.009, rows=3)
        outer.bar(-0.010 * Y, -0.011 * Y, .007 * scale, 32)
        inner = control(assembly, base + "/Inner", centre - 0.011 * Y)
        knurl_grip(inner, np.zeros(3), -Y, .006 * scale, KNOB - 0.011, teeth=18, rows=3)
    else:
        grip = control(assembly, base, centre, "HardRubber")
        knurl_grip(grip, -0.001 * Y, -Y, .007 * scale, 0.012, teeth=18, rows=3)


def main_controls(assembly, path, unit, width, height):
    row = unit["lower_edge"]
    origin = (row["up_mm"] * MM - height / 2) * Z - BEZEL * Y
    part = assembly.group(path)
    pairs = ((-1, "Left", ("Nearest", "DirectTo")), (1, "Right", ("Back", "Menu")))
    for sign, side, names in pairs:
        def at(inset):
            return origin + sign * (width / 2 - inset * MM) * X

        encoder(assembly, path, "Knob" + side, at(row["knob_inset_mm"]), double=True)
        for name, inset in zip(names, row["key_insets_mm"], strict=True):
            label = {"Nearest": "NRST", "DirectTo": "D", "Menu": "MENU", "Back": "BACK"}[name]
            key(assembly, path, name, at(inset), .014, .008, label)
        p = at(np.mean(row["key_insets_mm"]))
        part("Retainer", "SensorRims").bar(p, p - 0.0007 * Y, 0.0026, 24)
        part("DisplayOff", "LightSensor" + side).revolve(
            p, -Y, [(0.0006, 0.0021), (0.0010, 0.0019), (0.0012, 0.0013)]
        )
    frame(
        part("Charcoal", "CardSlot"), origin, 0.034, 0.008, 0.002, (0.028, 0.003), 0, 0.0018, 0.0006
    )
    part("HardRubber", "CardSlotFloor").plate(origin - 0.0001 * Y, 0.028, 0.003)


def at(x, z, protrusion=0):
    return MM * np.array([x, -10 - protrusion, z])


def buttons(assembly, path, specs, w, h):
    for name, text, x, z in specs:
        key(assembly, path, name, at(x, z), w * MM, h * MM, text)


def mode(assembly, path, width, height):
    """Control stations from the four-corner rectification of 0412."""
    part = assembly.group(path)
    frame(part("AnodizedBlack", "Bezel"), np.zeros(3), width, height, .002,
          (.010, .026), 0, BEZEL, .0009, .021)
    buttons(assembly, path, [
        ("Approach", "APR", -40, 15), ("Navigation", "NAV", -40, -1),
        ("Heading", "HDG", -59, -17), ("Track", "TRK", -40, -17),
        ("Autopilot", "AP", -20, 7), ("Level", "LVL", 0, 7),
        ("FlightDirector", "FD", -20, -9), ("YawDamper", "YD", 0, -9),
        ("Airspeed", "IAS", 40, 15), ("VerticalNavigation", "VNAV", 40, -1),
        ("VerticalSpeed", "VS", 40, -17), ("Altitude", "ALT", 59, -17)
    ], 12.5, 9.2)
    for name, x, text in (("HeadingKnob", -60, "HDG/TRK"), ("AltitudeKnob", 61, "ALT SEL")):
        encoder(assembly, path, name, at(x, 9))
        assembly.display(path + "/Legends/" + name, at(x, 21, .1), .024, .005, text)
        assembly.display(path + "/Legends/" + name + "Sync", at(x, -3, .1), .019, .004, "PUSH SYNC")
        part("Ivory").bar(at(x, 9), at(x, 9, .55), .0085, 32)
    for x in (-30, 10):
        part("Nylon").box(at(x, 0, .1), (.00042, .00025, .048))
    part("Nylon").bar(at(-10, 19), at(-10, 19, .5), .0024)
    for name, z in (("DN", 11), ("UP", -11)):
        assembly.display(path + "/Legends/" + name, at(13, z, .1), .005, .0035, name)
    part("Ivory").bar(at(13, 8, .1), at(13, -8, .1), .00035)
    wheel = control(assembly, path + "/PitchWheel", at(21, 0, -4), "HardRubber")
    knurl_grip(wheel, -.0036 * X, X, .011, .0072, teeth=32, rows=4)
    part("Retainer", "Spindle").bar(at(14, 0, -4), at(28, 0, -4), .0018)


def audio(assembly, path, width, height):
    part = assembly.group(path)
    part("AnodizedBlack", "Bezel").box(-.005 * Y, (width, BEZEL, height), .002, 5, bevel=.001)
    rows = [
        ("Com1", "Com2", "Nav1", "Nav2", "Music", "Music1", "Music2", "Squelch"),
        ("Mic1", "Mic2", "Play", "Aux", "Pilot", "Copilot", "Passengers", "Speaker"),
    ]
    labels = [("COM1", "COM2", "NAV1", "NAV2", "", "MUS1", "MUS2", "MAN\nSQ"),
              ("MIC1", "MIC2", "PLAY", "AUX", "PILOT", "COPLT", "PASS", "SPKR")]
    for names, texts, z in zip(rows, labels, (7, -7)):
        for name, label, x in zip(names, texts, (-49, -35, -22, -9, 10, 23, 36, 49)):
            key(assembly, path, name, at(x, z), .0105, .007, label)
            if name.startswith(("Mic", "Com")) or name in ("Pilot", "Copilot"):
                part("Nylon").box(at(x, z + 5.3, .18), (.003, .0005, .0009))
    # The unlettered audio key has a handset and note in the reference.
    music = assembly.group(path + "/Keys/Music")("Ivory", "Note")
    music.bar(-.0038 * Y - .0012 * Z, -.0038 * Y + .0018 * Z, .00027, 6)
    music.bar(-.0038 * Y + .0018 * Z, .0017 * X - .0038 * Y + .0011 * Z, .00036, 6)
    music.bar(-.0006 * X - .0037 * Y - .0014 * Z, -.0006 * X - .0042 * Y - .0014 * Z, .00084, 12)
    buttons(assembly, path, [("MarkerMute", "MKR\nMUTE", -71, 7)], 10, 7)
    for i, (letter, finish) in enumerate(zip("OMI", ("Blue", "Orange", "Ivory"))):
        pos = at(-60, 7 - i * 7)
        part(finish).box(pos, (.006, .0012, .0068))
        assembly.display(path + "/Legends/Marker" + letter, pos - .0007 * Y, .004, .005, letter)
    part("Blue").bar(at(0, 7), at(0, 7, .6), .0018)
    part("Nylon").bar(at(0, 0), at(0, 0, .6), .0016)
    part("Retainer").bar(at(-71, -9), at(-71, -9, .8), .0025)
    part("HardRubber").bar(at(-71, -9, .8), at(-71, -9, 1), .0017)
    encoder(assembly, path, "VolumeKnob", at(68, 1), True, .78)


def standby(assembly, path):
    encoder(assembly, path, "SettingKnob", at(30, -39), scale=.82)
    button = control(assembly, path + "/Keys/Power", at(-31, -39))
    button.revolve(np.zeros(3), -Y, [(0, .0047), (.002, .0047), (.003, .0039)])
    symbol = assembly.group(path + "/Keys/Power")("Ivory", "PowerMark")
    arc = np.linspace(.65, 2 * np.pi - .65, 19)
    symbol.sweep([.0024 * (np.sin(t) * X + np.cos(t) * Z) - .0031 * Y for t in arc], .00031, Y)
    symbol.bar(-.0031 * Y, -.0031 * Y + .0029 * Z, .00032)
    part = assembly.group(path)
    part("Nylon").bar(at(-16, -39), at(-16, -39, .4), .0017)
    part("DisplayOff", "CardSlot").box(at(0, -34), (.011, .001, .0014))


def navigator(assembly, path):
    encoder(assembly, path, "VolumeKnob", at(-71, 23), scale=.67)
    encoder(assembly, path, "TuningKnob", at(69, -21), True, .84)
    buttons(assembly, path, [("Home", "HOME", 70, 25), ("DirectTo", "D", 70, 5)], 10, 6)
    part = assembly.group(path)
    part("Ivory").bar(at(68, 18), at(68, 18, .5), .0017)
    part("Retainer").box(at(-70, -2, .6), (.005, .0015, .026), .001)
    part("HardRubber", "CardSlot").box(at(-70, -2, 1.4), (.002, .0004, .023))


def second_radio(assembly, path):
    encoder(assembly, path, "VolumeKnob", at(-71, -6), scale=.67)
    encoder(assembly, path, "TuningKnob", at(66, -3), True, .8)
    buttons(assembly, path, [
        ("Monitor", "MON", -71, 7), ("Com", "", -56, 7), ("Nav", "", -56, -6),
        ("Swap", "", 51, 9), ("Menu", "MENU", 68, 11),
    ], 9, 5)
    swap = assembly.group(path + "/Keys/Swap")("Ivory", "Arrows")
    swap.bar(-.0039 * Y - .0016 * Z, -.0039 * Y + .0016 * Z, .00025, 6)
    for side in (-1, 1):
        swap.bar(-.0039 * Y + side * .00125 * Z, -.0039 * Y + side * .0022 * Z, .00095, 8, tip=.00012)
    for name in ("Com", "Nav"):
        assembly.group(path + "/Keys/" + name)("Ivory", "Arrow").cap(
            np.array([[-.001, -.0038, -.0014], [.0015, -.0038, 0], [-.001, -.0038, .0014]])
        )


def transponder(assembly, path):
    buttons(assembly, path, [
        ("On", "ON", -63, 15), ("Standby", "SBY", -73, 6), ("Altitude", "ALT", -53, 6),
        ("Ident", "IDNT", -63, 4), ("Off", "OFF", -70, -4), ("Vfr", "VFR", -56, -4),
    ], 7.5, 5.8)
    buttons(assembly, path, [
        ("Function", "FUNC", 54, 12), ("Cursor", "CRSR", 69, 12),
        ("Clear", "CLR", 54, 0), ("Enter", "ENT", 69, 0),
    ], 11, 7)
    for i in range(10):
        key(assembly, path, f"Digit{i}", at(-70 + 15.5 * i, -15), .012, .0068, str(i))


def build(assembly, layout):
    units = layout["units"]
    panel_sheet.build(assembly, panel.FASCIA, units)
    plate = layout["registration"]
    w, h = np.array(plate["size_mm"]) * MM
    centre = np.array(plate["centre_m"])
    assembly.display(panel.FASCIA + "/Placards/Registration", centre - .0004 * Y, w, h, "REG")
    sheet_breakers(assembly)
    builders = {"StandbyDisplay": standby,
                "Navigator": navigator, "SecondRadio": second_radio, "Transponder": transponder}
    for name, unit in units.items():
        path = AVIONICS + name
        mount = UsdGeom.Xform.Define(assembly.stage, "/C172/" + path)
        mount.AddTranslateOp().Set(Gf.Vec3d(*unit["centre_m"]))
        mount.AddRotateXOp().Set(unit["tilt_deg"])
        part = assembly.group(path)
        width, height = np.array(unit["size_mm"]) * MM
        w, h = np.array(unit["cutout_mm"]) * MM
        if name == "MainDisplay":
            depth = unit["overall_depth_mm"] * MM - BEZEL - KNOB
        else:
            depth = unit["behind_panel_mm"] * MM
        part("Charcoal", "Chassis").box(
            depth / 2 * Y, (w - .001, depth, h - .001), .003, 5, bevel=.001
        )
        if "lit_mm" in unit:
            display(assembly, path, unit, width, height)
        if name == "MainDisplay":
            for i in (-1, 1):
                for j in (-1, 1):
                    p = i * (width / 2 - .006) * X + j * (height / 2 - .006) * Z
                    retaining_screw(part, p - BEZEL * Y, -Y, .0024)
            main_controls(assembly, path, unit, width, height)
        elif name == "ModeController":
            mode(assembly, path, width, height)
        elif name == "AudioPanel":
            audio(assembly, path, width, height)
        else:
            builders[name](assembly, path)


def sheet_breakers(assembly):
    part = assembly.group(panel.FASCIA + "/Breakers")
    for row, (z, amps, titles) in enumerate((
        (.040, [5, 3, 3, 5], ["PFD", "ATT", "EIS", "USB"]),
        (.006, [5, 5, 5, 5, 5, 5, 5, 5, 10, 3],
         ["SPARE", "GAD", "SPARE", "COM2", "GPS1", "COM1", "XPDR", "", "SPARES", ""]),
    )):
        for i, (amp, title) in enumerate(zip(amps, titles)):
            c = np.array([-.456 + i * .021, panel_sheet.FRONT, z])
            part("Brushed").bar(c, c - .003 * Y, .008, 6)
            part("HardRubber").revolve(c, -Y, [(.003, .006), (.010, .006), (.011, .005)])
            path = panel.FASCIA + f"/Breakers/Row{row}/Button{i}"
            assembly.display(path, c - .0112 * Y, .007, .006, str(amp))
            if title:
                width = .061 if title == "SPARES" else .0208
                assembly.display(path + "Label", c - .015 * Z - .0005 * Y, width, .008, title)

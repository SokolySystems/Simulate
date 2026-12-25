"""N642SP panel. Unit coordinates are metres from the mounting plane, -Y toward the pilot."""

import numpy as np
import panel
import panel_sheet
from pxr import Gf, UsdGeom
from surfaces import X, Y, Z, fluted_grip, knurl_grip, retaining_screw, rounded, window_frame

MM = 0.001
# Main unit only. The stack has longer concentric grips (0411–0413).
BEZEL = 0.010
KNOB = 0.020
AVIONICS = panel.FASCIA + "/Avionics/"


def display(assembly, path, unit, width, height):
    """The four lit corners carry just the plate UVs. Glass and border are separate parts."""
    w, h = np.array(unit["lit_mm"]) * MM
    z = height / 2 - unit["lit_top_mm"] * MM - h / 2
    part = assembly.group(path)
    x = unit.get("lit_x_mm", 0) * MM
    centre = x * X + z * Z
    window = (w + 0.004, h + 0.004)
    main = path.endswith("MainDisplay")
    bezel = part("AnodizedBlack", "Bezel")
    window_frame(bezel, np.zeros(3), width, height, .006 if main else .002,
                 window, z, BEZEL, .0016 if main else .00085, x)
    if main:
        # The bottom left cheek flares beyond the switch row in 0394.
        # Ease it into the outside corner without changing the lit recess.
        for points in bezel.points:
            corner = np.clip((-points[:, 0] - width / 2 + .010) / .005, 0., 1.)
            corner *= np.clip((-points[:, 2] - height / 2 + .021) / .015, 0., 1.)
            points[:, 0] -= .0014 * corner
    part("DisplayOff", "Mask").box(centre - .0034 * Y, (w + .005, .0068, h + .005), .002, 5)
    assembly.group(path, "display_surface")("DarkLCD", "Screen").plate(centre - .007 * Y, w, h)
    assembly.group(path, "cabin_glass")("BlackGlass", "CoverGlass").plate(centre - .008 * Y, *window)


def control(assembly, path, origin, material="Yoke"):
    """A translating key or rotating grip owns its geometry in its own local frame."""
    assembly.origins[path] = origin
    parent, name = path.rsplit("/", 1)
    return assembly.group(parent)(material, name)


def legend_uvs(u, v):
    """Inset the ink margins on the baked strip, leaving the four plate corners fixed."""
    return [(u, 1 - v), (1 - u, 1 - v), (1 - u, v), (u, v)]


def key(assembly, path, name, centre, width=0.016, height=0.010, label=None):
    assembly.group(path)("Blue" if name == "Level" else "HardRubber",
                         "LevelFrame" if name == "Level" else "KeySurrounds").box(
        centre, (width + 0.002, 0.0016, height + 0.002), 0.0024, 4, bevel=0.0006
    )
    depth = .002 if path.endswith("/ModeController") else .0036
    digit = path.endswith("/Transponder") and name.startswith("Digit")
    if digit:
        depth = .00423
    if label:
        legend = path + "/Keys/" + name + "/Legend"
        ink = -(depth + .0001) * Y
        if digit and name in ("Digit8", "Digit9"):
            ink -= .00132 * X
            mark = assembly.group(path + "/Keys/" + name)("Ivory", "StepMark")
            up = 1 if name == "Digit8" else -1
            tip = .00148 * up * Z
            mid = .00147 * X - (depth + .00012) * Y
            base = mid - tip * .85
            arrow = np.array([base - .00131 * X, base + .00131 * X, mid + tip])
            mark.loft([arrow+.00014*Y, arrow][::up])
        assembly.display(legend, ink, width * .94, height * .73, label)
        if path.endswith("/ModeController"):
            assembly.uvs[legend] = legend_uvs(.062 if len(label) <= 3 else .012, .037)
    button = control(assembly, path + "/Keys/" + name, centre)
    button.box(-depth / 2 * Y, (width, depth, height), .0019, 4, bevel=.0008)
    if name in ("Autopilot", "Level"):
        # The inset keyline follows the button, including the cyan LVL rim.
        line = assembly.group(path + "/Keys/" + name)("Ivory" if name == "Autopilot" else "Blue")
        t = .00038 if name == "Autopilot" else .00085
        loops = []
        for inset, rise in ((0, 0), (0, .00018), (t, .00018), (t, 0)):
            w = .0106 + t - inset * 2
            h = .0074 + t - inset * 2
            u, v = rounded(w, h, .0011 - inset, 3).T
            loops.append(np.outer(u, X) + np.outer(v, Z) - (depth + rise) * Y)
        line.loft(loops, closed=True)


def encoder(assembly, path, name, centre, double=False, scale=1.0):
    """Concentric, independently rotatable grips. Axis is local Y."""
    base = path + "/" + name
    collar = assembly.group(path)("Retainer", "KnobSeats")
    collar.bar(centre, centre - 0.001 * Y, scale * (0.010 if double else 0.008), 32)
    if double:
        shoulder, reach = (.011, KNOB) if path.endswith("MainDisplay") else (.016, .030)
        if path.endswith("SecondRadio"):
            reach = .0294
        outer = control(assembly, base + "/Outer", centre, "HardRubber")
        fluted_grip(outer, -0.001 * Y, -Y, .009 * scale, shoulder - .002, teeth=40)
        outer.bar((.001 - shoulder) * Y, -shoulder * Y, .007 * scale, 32)
        inner = control(assembly, base + "/Inner", centre - shoulder * Y)
        fluted_grip(inner, np.zeros(3), -Y, .006 * scale, reach - shoulder, teeth=30)
    else:
        grip = control(assembly, base, centre, "HardRubber")
        reach = .015 if name in ("HeadingKnob", "AltitudeKnob") else .012
        fluted_grip(grip, -.001 * Y, -Y, .007 * scale, reach, teeth=24)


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
    window_frame(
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
    window_frame(part("AnodizedBlack", "Bezel"), np.zeros(3), width, height, .002,
          (.010, .026), 0, BEZEL, .0009, .021)
    # Face intersections, in the bezel frame, from 0397 and 0411–13.
    # The two centre rows sit between the three outboard rows.
    buttons(assembly, path, [
        ("Approach", "APR", -39.55, 12.70), ("Navigation", "NAV", -39.75, -2.95),
        ("Heading", "HDG", -59.64, -18.49), ("Track", "TRK", -39.65, -18.09),
        ("Autopilot", "AP", -19.66, 4.87), ("Level", "LVL", -.29, 5.01),
        ("FlightDirector", "FD", -20.10, -10.32), ("YawDamper", "YD", -.63, -10.1),
        ("Airspeed", "IAS", 37.14, 13.25), ("VerticalNavigation", "VNAV", 37.65, -2.38),
        ("VerticalSpeed", "VS", 37.88, -17.74), ("Altitude", "ALT", 56.50, -18.08)
    ], 12.5, 9.2)
    for name, x, z, text in (("HeadingKnob", -58.8, 7.2, "HDG/TRK"),
                              ("AltitudeKnob", 57.1, 7.45, "ALT SEL")):
        encoder(assembly, path, name, at(x, z))
        assembly.display(path + "/Legends/" + name, at(x, z + 12.5, .1), .024, .005, text)
        assembly.display(path + "/Legends/" + name + "Sync", at(x, z - 11.5, .1), .019, .004, "PUSH SYNC")
        part("Ivory").bar(at(x, z), at(x, z, .55), .0085, 32)
    for x in (-30, 8.8):
        part("Nylon").box(at(x, 0, .1), (.00042, .00025, .048))
    part("Nylon").bar(at(-10.5, 17.5), at(-10.5, 17.5, .5), .0024)
    for name, z in (("DN", 11), ("UP", -11)):
        assembly.display(path + "/Legends/" + name, at(11.75, z, .1), .005, .0035, name)
    part("Ivory").bar(at(11.75, 8, .1), at(11.75, -8, .1), .00035)
    for sign in (-1, 1):
        tip = np.array([at(11.75 - sign * 1.2, sign * 6.4), at(11.75 + sign * 1.2, sign * 6.4),
                        at(11.75, sign * 8.7)])
        part("Ivory").loft([tip, tip - .00042 * Y])
    wheel = control(assembly, path + "/PitchWheel", at(21, -1, -4.5), "HardRubber")
    knurl_grip(wheel, -.0036 * X, X, .011, .0072, teeth=32, rows=4)
    part("Retainer", "Spindle").bar(at(14, -1, -4.5), at(28, -1, -4.5), .0018)


def audio(assembly, path, width, height):
    part = assembly.group(path)
    part("AnodizedBlack", "Bezel").box(-.005 * Y, (width, BEZEL, height), .002, 5, bevel=.001)
    rows = [
        ("Com1", "Com2", "Nav1", "Nav2", "Music", "Music1", "Music2", "Squelch"),
        ("Mic1", "Mic2", "Play", "Aux", "Pilot", "Copilot", "Passengers", "Speaker"),
    ]
    labels = [("COM1", "COM2", "NAV1", "NAV2", "", "MUS1", "MUS2", "MAN\nSQ"),
              ("MIC1", "MIC2", "PLAY", "AUX", "PILOT", "COPLT", "PASS", "SPKR")]
    # The two banks of four keys have different pitches across the divider.
    columns = (-49.82, -36.32, -23.24, -9.98, 8.27, 21.58, 34.47, 47.81)
    for names, texts, z in zip(rows, labels, (6.34, -6.93)):
        for name, label, x in zip(names, texts, columns):
            key(assembly, path, name, at(x, z), .0105, .007, label)
            if name.startswith(("Mic", "Com")) or name in ("Pilot", "Copilot"):
                part("Nylon").box(at(x, z + 5.3, .18), (.003, .0005, .0009))
    # The unlettered audio key has a handset and note in the reference.
    music = assembly.group(path + "/Keys/Music")("Ivory", "Note")
    music.bar(-.0038 * Y - .0012 * Z, -.0038 * Y + .0018 * Z, .00027, 6)
    music.bar(-.0038 * Y + .0018 * Z, .0017 * X - .0038 * Y + .0011 * Z, .00036, 6)
    music.bar(-.0006 * X - .0037 * Y - .0014 * Z, -.0006 * X - .0042 * Y - .0014 * Z, .00084, 12)
    buttons(assembly, path, [("MarkerMute", "MKR\nMUTE", -71.4, 5.85)], 10, 7)
    for i, (letter, finish) in enumerate(zip("OMI", ("Blue", "Orange", "Ivory"))):
        pos = at(-60.7, 6.36 - i * 6.8)
        part(finish).box(pos, (.006, .0012, .0068))
        assembly.display(path + "/Legends/Marker" + letter, pos - .0007 * Y, .004, .005, letter)
    part("Blue").bar(at(0, 7), at(0, 7, .6), .0018)
    part("Nylon").bar(at(0, 0), at(0, 0, .6), .0016)
    part("Retainer").bar(at(-71, -9), at(-71, -9, .8), .0025)
    part("HardRubber").bar(at(-71, -9, .8), at(-71, -9, 1), .0017)
    encoder(assembly, path, "VolumeKnob", at(71.6, .25), True, .78)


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
    encoder(assembly, path, "VolumeKnob", at(-71, 25), scale=.67)
    encoder(assembly, path, "TuningKnob", at(70, -20.5), True, .84)
    buttons(assembly, path, [("Home", "HOME", 70, 25), ("DirectTo", "D", 70, 5)], 10, 6)
    part = assembly.group(path)
    part("Ivory").bar(at(68, 18), at(68, 18, .5), .0017)
    part("Retainer").box(at(-70, -2, .6), (.005, .0015, .026), .001)
    part("HardRubber", "CardSlot").box(at(-70, -2, 1.4), (.002, .0004, .023))


def second_radio(assembly, path):
    encoder(assembly, path, "VolumeKnob", at(-71, -6), scale=.67)
    encoder(assembly, path, "TuningKnob", at(64.4, -.15), True, .8)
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


def mode_ring(assembly, path):
    """Five radial switches surround a round IDNT button on the left of the transponder."""
    seat = assembly.group(path)("HardRubber", "KeySurrounds")
    hub = at(-63.10, 6.51)
    seat.bar(hub + .0003 * Y, hub - .0008 * Y, .01355, 40)
    # Centres in 0411 and 0412, in the same face plane as the number row.
    for name, label, x, z, angle in (
        ("On", "ON", -62.98, 16.37, 0), ("Standby", "SBY", -71.72, 9.50, -72),
        ("Altitude", "ALT", -54.12, 9.65, 72), ("Ident", "IDNT", -63.10, 6.51, 0),
        ("Off", "OFF", -68.38, -1.01, 36), ("Vfr", "VFR", -57.15, -.72, -36),
    ):
        key_path = path + "/Keys/" + name
        part = control(assembly, key_path, at(x, z))
        c, s = np.cos(np.radians(angle)), np.sin(np.radians(angle))
        axes = (c * X - s * Z, Y, s * X + c * Z)
        if name == "Ident":
            part.revolve(np.zeros(3), -Y, [(0., .0046), (.0034, .0046),
                         (.004, .00415), (.00423, .0038)], 28)
        else:
            part.box(-.002115 * Y, (.00895, .00423, .00512), .0016, 4,
                     axes=axes, bevel=.00065)
        legend = key_path + "/Legend"
        assembly.display(legend, -.00433 * Y, .0078, .0038, label)
        assembly.meshes[legend].points[0] = assembly.meshes[legend].points[0] @ np.array(axes)


def transponder(assembly, path):
    mode_ring(assembly, path)
    buttons(assembly, path, [
        ("Function", "FUNC", 54, 12), ("Cursor", "CRSR", 69, 12),
        ("Clear", "CLR", 54, 0), ("Enter", "ENT", 69, 0),
    ], 11, 7)
    # Face centres in 0409 and 0411–0413. The step keys sit below CLR and ENT
    # with a wider gap after 7 than between adjacent octal digits.
    for i in range(10):
        x = -70.88 + 15.28 * i + (2.84 if i >= 8 else 0)
        z = -13.13 + .17 * i
        key(assembly, path, f"Digit{i}", at(x, z), .00965, .00635, str(i))


def build(assembly, layout):
    from cabin_stations import PANEL_FRAME
    units = layout["units"]
    panel_sheet.build(assembly, panel.FASCIA, units)
    plate = layout["registration"]
    w, h = np.array(plate["size_mm"]) * MM
    centre = np.array(plate["centre_m"])
    registration = panel.FASCIA + "/Placards/Registration"
    assembly.display(registration, centre - .0004 * Y, w, h, "REG")
    assembly.uvs[registration] = legend_uvs(.128, .122)
    sheet_breakers(assembly)
    builders = {"StandbyDisplay": standby,
                "Navigator": navigator, "SecondRadio": second_radio, "Transponder": transponder}
    for name, unit in units.items():
        path = AVIONICS + name
        mount = UsdGeom.Xform.Define(assembly.stage, "/C172/" + path)
        mount.AddTranslateOp().Set(Gf.Vec3d(*(PANEL_FRAME + unit["centre_m"])))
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
        if name != "StandbyDisplay":
            # Painted mounting lip around the chassis, between the rack and bezel.
            gap = panel_sheet.FRONT - unit["centre_m"][1]
            if gap > .0001:
                part("Charcoal", "Chassis").box(.5*gap*Y, (width-.001, gap, height-.001), .002)
        if name == "StandbyDisplay":
            # The instrument projects beyond the mounting sheet on a
            # shallow square shoulder. Leave its recessed lit rectangle alone.
            part("AnodizedBlack", "Shoulder").box(
                .0026 * Y, (width - .001, .0054, height - .001), .002, 4, bevel=.0004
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
    for row, (amps, titles) in enumerate((
        ([5, 3, 3, 5], ["PFD", "ATT", "EIS", "USB"]),
        ([5, 5, 5, 5, 5, 5, 5, 5, 10, 3],
         ["SPARE", "GAD", "SPARE", "COM2", "GPS1", "COM1", "XPDR", "", "SPARES", ""]),
    )):
        for i, (amp, title) in enumerate(zip(amps, titles)):
            # The mounting nut and the cap face have different parallax in
            # 0394 and 0408. Keep the washer against the sheet at all stations.
            if row:
                # The last six stations resolve individually in 0408.
                x = -.472114 + i * .020619 + .001 * np.interp(
                    i, [0, 1, 3, 5, 7, 9], [.85, .16, .06, -.24, -.44, -.20])
                # Independent cap centres in 0394 and 0408, in millimetres.
                x += .001 * (0., 0., 0., 0., .12, .16, .31, .13, .59, .67)[i]
                height = .001 * (7.93, 7.85, 7.77, 7.86, 7.43, 7.32, 7.53, 7.47, 7.44, 7.73)[i]
            else:
                x = -.47043 + i * .020074
                height = (.03876, .03916, .03949, .03999)[i]
            # 0394 and 0408 resolve the breaker drilling separately
            # from the display. The cap stands 2 mm closer to the nut.
            x += .00177
            height += .00150
            if row and i == 3:
                x += .00077
                height += .00044
            c = np.array([x, panel_sheet.FRONT + panel_sheet.setback(x, height), height])
            collar = part("Alloy", "Brushed")
            # The outer lip of the mounting washer is visible over
            # the plunger. Do not move the button or its number.
            if row and i >= 4:
                c += np.interp(i, [4, 5, 6], [.55, .08, 1.]) * (.00034 * X + .00033 * Z)
            collar.bar(c, c - .0013 * Y, .00765, 24)
            collar.bar(c - .0008 * Y, c - .0034 * Y, .0075, 6)
            # The hex shoulder leads into two narrow turns on the sleeve.
            # A shallow dished rim catches light around the rubber cap.
            collar.revolve(c, -Y, [(.0034, .0066), (.0038, .0069), (.0041, .0068),
                                   (.0044, .0063), (.0047, .0066), (.0051, .0063),
                                   (.0052, .00595), (.0051, .00538), (.0046, .00532)], 24, True)
            # Raised edge of the spring washer shows beyond the six flats.
            collar.revolve(c, -Y, [(.0012, .00765), (.0016, .00775), (.0018, .0072),
                                   (.0018, .0065), (.0012, .0065)], 24, True)
            face = np.array([x, .599179 - .000111 * i - .001206 * (row == 0), height])
            # Matched 0394 and 0408 cap centres. The deeper hex nut
            # stays against the sheet while the plunger ends stand proud.
            if row:
                face[1] += .000385 + .00036 * (i - 4) + .00060 * (i >= 7)
                face[0] += .001 * (0., 0., -.19, -.24, -.035, -.05, .06, .03, .13, -.12)[i]
                face[1] += .001 * (0., 0., 0., -.25, -.05, .04, .12, .23, .17, .1)[i]
                face[2] -= .001 * (.4, .57, .28, .58, .05, .11, .13, .08, .19, .28)[i]
            part("HardRubber").revolve(face, Y, [
                (.0002, .00365), (.00005, .0042), (.0003, .00455), (.0009, .00494),
                (.0014, .00510), (.002, .00508),
                (.0023, .0047), (.003, .0047), (.0032, .0051), (c[1] - face[1] - .004, .0052)], 24)
            path = panel.FASCIA + f"/Breakers/Row{row}/Button{i}"
            assembly.display(path, face - .00018 * Y, .0061, .0064, str(amp))
            assembly.uvs[path] = legend_uvs(.044, .06)
            if title:
                breaker_legend(assembly, path, title, row, i)


def breaker_legend(assembly, path, title, row, i):
    """0394 and 0408. The strip spacing changes between COM2 and GPS1."""
    upper = [(-470.55, 14), (-452.42, 14), (-432.81, 13), (-412.55, 15)]
    lower = [(-474.1, 20.7), (-452.93, 16), (-432.18, 21.3), (-411.80, 18.87),
             (-388.68, 17.84), (-367.60, 18), (-345.52, 18), None, (-308.60, 44.1)]
    x, width = (upper if row == 0 else lower)[i]
    x += 1.77
    z = .02643 - .00008 * i if row == 0 else -.00568 + .000143 * i
    if row == 1:
        # The strip drops slightly towards XPDR. The central words
        # share a higher baseline in the 0408 close view.
        z -= .00022 * min(1., i / 3) + .00012 * np.clip(i - 4, 0, 1)
    text = "-- SPARES --" if title == "SPARES" else title
    name = path + "Label"
    y = panel_sheet.FRONT + panel_sheet.setback(x * MM, z)
    assembly.display(name, np.array([x * MM, y - .0008, z]), width * MM, .008, text)
    if title in ("PFD", "EIS", "ATT", "USB"):
        assembly.uvs[name] = legend_uvs(.089, .094)
    elif title == "SPARE":
        assembly.uvs[name] = legend_uvs(.075, .094)
    elif title in ("COM1", "GPS1", "XPDR"):
        assembly.uvs[name] = legend_uvs(.112 if title == "GPS1" else .105, .092)
    elif title == "COM2":
        assembly.uvs[name] = legend_uvs(.087, .092)
    elif title == "SPARES":
        assembly.uvs[name] = legend_uvs(.049, .088)
    else:
        assembly.uvs[name] = legend_uvs(.071, .094)
    # Continuous matte backing visible between the inscriptions.
    if i == 0:
        strip = assembly.group(panel.FASCIA + "/Breakers")("HardRubber", "LabelStrips")
        stations = (-486, -360, -329, -282, -278.63) if row else (-480, -401)
        profile = []
        for station in stations:
            sx = station * MM + .00177
            sy = panel_sheet.FRONT + panel_sheet.setback(sx, z) - .00023
            sz = z + .0075 * (sx + (.381 if row else .440)) + (.00051 if row else 0.)
            profile.append([(sx, sy + a, sz + b) for a, b in
                            [(-.0002, -.0058), (.0002, -.0058), (.0002, .0058), (-.0002, .0058)]])
        strip.loft(profile)

"""N642SP panel. Unit coordinates are metres from the mounting plane, -Y toward the pilot."""

import numpy as np
import switchgear
import panel_metal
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
    offset = unit.get("rim_x_mm", 0) * MM
    window_frame(bezel, offset * X, width, height, .006 if main else .002,
                 window, z, BEZEL, .0016 if main else .00085, x-offset,
                 lip_left=.00125 if path.endswith(("Transponder", "SecondRadio")) else 0.,
                 splay=.0048 if path.endswith("Navigator") else 0.)
    if main:
        # The bottom left cheek flares beyond the switch row in 0394.
        # Ease it into the outside corner without changing the lit recess.
        for points in bezel.points:
            corner = np.clip((-points[:, 0] - width / 2 + .010) / .005, 0., 1.)
            corner *= np.clip((-points[:, 2] - height / 2 + .021) / .015, 0., 1.)
            points[:, 0] -= .0014 * corner
    part("DisplayOff", "Mask").box(centre - .0034 * Y, (w + .005, .0068, h + .005), .002, 5)
    assembly.group(path, "display_surface")("DarkLCD", "Screen").plate(centre - .007 * Y, w, h)
    if "pixels" in unit:
        assembly.screens[path + "/Screen"] = unit["pixels"]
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
        depth = .00245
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
            label = {"Nearest": "NRST", "DirectTo": "⇥", "Menu": "MENU", "Back": "BACK"}[name]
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


def lamp(assembly, path, name, finish):
    """A lamp of the avionics is a part of its own, which they light."""
    return assembly.group(path + "/Lamps", "panel_lamp")(finish, name)


def mode(assembly, path, width, height):
    """Control stations from the four-corner rectification of 0412."""
    part = assembly.group(path)
    # Keep the specified rack width. The outer moulding sits slightly
    # right of the control axes in both 0412 and 0413.
    window_frame(part("AnodizedBlack", "Bezel"), .00145*X, width, height, .002,
                 (.010, .026), 0, BEZEL, .0009, .01955)
    # Face intersections, in the bezel frame, from 0397 and 0411–13.
    # The two centre rows sit between the three outboard rows.
    keys = [
        ("Approach", "APR", -38.57, 13.82), ("Navigation", "NAV", -38.42, -1.49),
        ("Heading", "HDG", -58.14, -17.16), ("Track", "TRK", -38.39, -17.14),
        ("Autopilot", "AP", -18.75, 6.41), ("Level", "LVL", 1.41, 6.49),
        ("FlightDirector", "FD", -18.79, -9.54), ("YawDamper", "YD", .55, -9.84),
        ("Airspeed", "IAS", 38.8, 14.4), ("VerticalNavigation", "VNAV", 37.9, -1.79),
        ("VerticalSpeed", "VS", 39.29, -16.88), ("Altitude", "ALT", 56.98, -17.15)
    ]
    buttons(assembly, path, keys, 12.5, 9.2)
    # A mode light above every key, 190-01115-01, section 24.10.4 and figure 13-1. The figure has no
    # dimensions: their size and their distance from the key are estimated.
    for name, _, x, z in keys:
        tip = np.array([at(x + 2.3, z + 8.4), at(x - 2.3, z + 8.4), at(x, z + 5.9)])
        lamp(assembly, path, name, "KeyLens").loft([tip, tip - .0003 * Y])
    for name, x, z, text in (("HeadingKnob", -57.01, 8.30, "HDG/TRK"),
                              ("AltitudeKnob", 58.23, 8.41, "ALT SEL")):
        encoder(assembly, path, name, at(x, z))
        assembly.display(path + "/Legends/" + name, at(x, z + 12.5, .1), .024, .005, text)
        assembly.display(path + "/Legends/" + name + "Sync", at(x, z - 11.5, .1), .019, .004, "PUSH SYNC")
        part("Ivory").bar(at(x, z), at(x, z, .55), .0085, 32)
    for x in (-27.5, 8.8):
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


def key_light(assembly, path, name, x, z):
    """The light above a key of the audio panel. Every key has one, 190-01134-12, "Controls". Six of
    them were seen lit, and their size and place are those of all."""
    lamp(assembly, path, name, "KeyLens").box(at(x, z + 5.3, .18), (.003, .0005, .0009))


def marker_letter(mesh, letter, face):
    """A dark letter on the lens of a marker beacon, whose light shows around it."""
    wide, high, thick, proud = .0032, .0040, .00062, .00012
    if letter == "O":
        loops = []
        for inset, rise in ((0, 0), (0, proud), (thick, proud), (thick, 0)):
            w, h = wide - 2 * inset, high - 2 * inset
            u, v = rounded(w, h, .49 * w, 5).T
            loops.append(face + np.outer(u, X) + np.outer(v, Z) - rise * Y)
        mesh.loft(loops, closed=True)
        return
    side, top = (wide - thick) / 2, high / 2
    strokes = {
        "M": (((-side, -top), (-side, top)), ((side, -top), (side, top)),
              ((-side, top - thick / 2), (0, -top / 3)), ((0, -top / 3), (side, top - thick / 2))),
        "I": (((0, -top), (0, top)),),
    }[letter]
    for begin, end in np.array(strokes):
        along = (end - begin) / np.linalg.norm(end - begin)
        beside = np.array([-along[1], along[0]]) * thick / 2
        corners = np.array([begin - beside, end - beside, end + beside, begin + beside])
        base = face + np.outer(corners[:, 0], X) + np.outer(corners[:, 1], Z)
        mesh.loft([base, base - proud * Y])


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
    columns = (-48.73, -35.32, -22.95, -9.39, 7.95, 21.04, 34.11, 47.43)
    for names, texts, z in zip(rows, labels, (6.21, -6.45)):
        for name, label, x in zip(names, texts, columns):
            key(assembly, path, name, at(x, z), .0105, .007, label)
            key_light(assembly, path, name, x, z)
    # The unlettered audio key has a handset and note in the reference.
    music = assembly.group(path + "/Keys/Music")("Ivory", "Note")
    music.bar(-.0038 * Y - .0012 * Z, -.0038 * Y + .0018 * Z, .00027, 6)
    music.bar(-.0038 * Y + .0018 * Z, .0017 * X - .0038 * Y + .0011 * Z, .00036, 6)
    music.bar(-.0006 * X - .0037 * Y - .0014 * Z, -.0006 * X - .0042 * Y - .0014 * Z, .00084, 12)
    buttons(assembly, path, [("MarkerMute", "MKR\nMUTE", -71.4, 5.85)], 10, 7)
    # Its light is level with those of the upper row, 190-01134-12, "Volume/Squelch Control". The same
    # figure shows the scale: the lowest bar is the first, and the place is read between MAN SQ
    # and the knob, which stand a little closer together there than in the photographs.
    key_light(assembly, path, "MarkerMute", -71.4, 6.21)
    for i in range(8):
        bar = at(57, -3.05 + 2.14 * i, .18)
        lamp(assembly, path, f"Scale{i + 1}", "KeyLens").box(bar, (.00245, .0005, .00134))
    for i, (name, finish) in enumerate((("Outer", "BlueLens"), ("Middle", "AmberLens"),
                                        ("Inner", "WhiteLens"))):
        pos = at(-60.7, 6.36 - i * 6.8)
        lamp(assembly, path, "Marker" + name, finish).box(pos, (.006, .0012, .0068))
        marker_letter(assembly.group(path + "/Legends")("AnodizedBlack", "Marker" + name),
                      name[0], pos - .0006 * Y)
    part("Blue").bar(at(0, 7), at(0, 7, .6), .0018)
    part("Nylon").bar(at(0, 0), at(0, 0, .6), .0016)
    part("Retainer").bar(at(-71, -9), at(-71, -9, .8), .0025)
    part("HardRubber").bar(at(-71, -9, .8), at(-71, -9, 1), .0017)
    encoder(assembly, path, "VolumeKnob", at(70.28, .14), True, .78)


def standby(assembly, path):
    encoder(assembly, path, "SettingKnob", at(30, -37.2), scale=.82)
    button = control(assembly, path + "/Keys/Power", at(-31, -37.2))
    button.revolve(np.zeros(3), -Y, [(0, .0047), (.002, .0047), (.003, .0039)])
    symbol = assembly.group(path + "/Keys/Power")("Ivory", "PowerMark")
    arc = np.linspace(.65, 2 * np.pi - .65, 19)
    symbol.sweep([.0024 * (np.sin(t) * X + np.cos(t) * Z) - .0031 * Y for t in arc], .00031, Y)
    symbol.bar(-.0031 * Y, -.0031 * Y + .0029 * Z, .00032)
    part = assembly.group(path)
    part("Nylon").bar(at(-16, -37.2), at(-16, -37.2, .4), .0017)
    part("DisplayOff", "CardSlot").box(at(0, -31.1), (.011, .001, .0014))
    part("RimNickel").bar(at(0, -37.2), at(0, -37.2, .5), .0022, 14)
    part("HardRubber").bar(at(0, -37.2, .5), at(0, -37.2, .6), .00155, 12)


def navigator(assembly, path):
    encoder(assembly, path, "VolumeKnob", at(-69.73, 24.79), scale=.67)
    encoder(assembly, path, "TuningKnob", at(70.14, -20.93), True, .84)
    buttons(assembly, path, [("Home", "HOME", 70, 25), ("DirectTo", "⇥", 70, 5)], 10, 6)
    part = assembly.group(path)
    part("Ivory").bar(at(68, 18), at(68, 18, .5), .0017)
    part("Retainer").box(at(-70, -2, .6), (.005, .0015, .026), .001)
    part("HardRubber", "CardSlot").box(at(-70, -2, 1.4), (.002, .0004, .023))
    for z in np.linspace(-12, 8, 7):
        part("Retainer").bar(at(-71, z, 1.6), at(-69, z, 1.6), .00026, 5)


def second_radio(assembly, path):
    encoder(assembly, path, "VolumeKnob", at(-70.28, -7.57), scale=.67)
    encoder(assembly, path, "TuningKnob", at(65.25, -1.80), True, .8)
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
    hub = at(-62.42, 4.23)
    seat.bar(hub + .0003 * Y, hub - .0008 * Y, .01355, 40)
    # Centres in 0411 and 0412, in the same face plane as the number row.
    for name, label, x, z, angle in (
        ("On", "ON", -62.44, 13.50, 0), ("Standby", "SBY", -71.14, 6.94, -72),
        ("Altitude", "ALT", -53.57, 7.27, 72), ("Ident", "IDNT", -62.42, 4.23, 0),
        ("Off", "OFF", -67.93, -3.70, 36), ("Vfr", "VFR", -56.66, -2.58, -36),
    ):
        key_path = path + "/Keys/" + name
        part = control(assembly, key_path, at(x, z))
        c, s = np.cos(np.radians(angle)), np.sin(np.radians(angle))
        axes = (c * X - s * Z, Y, s * X + c * Z)
        if name == "Ident":
            part.revolve(np.zeros(3), -Y, [(0., .0046), (.00135, .0046),
                         (.00174, .00415), (.00190, .0038)], 28)
        else:
            part.box(-.00095 * Y, (.00895, .0019, .00512), .0016, 4,
                     axes=axes, bevel=.00065)
        legend = key_path + "/Legend"
        assembly.display(legend, -.002 * Y, .0078, .0038, label)
        assembly.meshes[legend].points[0] = assembly.meshes[legend].points[0] @ np.array(axes)


def transponder(assembly, path):
    mode_ring(assembly, path)
    buttons(assembly, path, [
        ("Function", "FUNC", 54, 12), ("Cursor", "CRSR", 69, 12),
        ("Clear", "CLR", 54, 0), ("Enter", "ENT", 69, 0),
    ], 11, 7)
    # Face centres in 0409 and 0411–0413. The step keys sit below CLR and ENT
    # with a wider gap after 7 than between adjacent octal digits.
    centres = ((-70.13, -14.87), (-54.95, -14.46), (-39.81, -13.42), (-24.35, -14.55),
               (-9.63, -13.81), (5.75, -13.59), (20.96, -13.56), (36.17, -13.33),
               (55.62, -13.32), (72.08, -14.42))
    for i, (x, z) in enumerate(centres):
        key(assembly, path, f"Digit{i}", at(x, z), .00965, .00635, str(i))


def build(assembly, layout):
    from cabin_stations import PANEL_FRAME, PITCH_DEG, to_model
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
        mount.AddTranslateOp().Set(Gf.Vec3d(*to_model(PANEL_FRAME + unit["centre_m"])))
        mount.AddRotateXOp().Set(float(PITCH_DEG + unit["tilt_deg"]))
        part = assembly.group(path)
        width, height = np.array(unit["size_mm"]) * MM
        rim = unit.get("rim_x_mm", 0) * MM * X
        w, h = np.array(unit["cutout_mm"]) * MM
        if name == "MainDisplay":
            depth = unit["overall_depth_mm"] * MM - BEZEL - KNOB
        else:
            depth = unit["behind_panel_mm"] * MM
        part("Charcoal", "Chassis").box(
            depth / 2 * Y, (w - .001, depth, h - .001), .003, 3, bevel=.001
        )
        if name != "StandbyDisplay":
            # Painted mounting lip around the chassis, between the rack and bezel.
            gap = panel_sheet.FRONT - unit["centre_m"][1]
            if gap > .0001:
                # The flange seen edge on in 0413 extends past the right
                # edge of the large display. The front bezel stays centred.
                tab = .0022 if name == "MainDisplay" else 0.
                part("Charcoal", "Chassis").box(rim + .5*(gap*Y + tab*X),
                                               (width-.001 + tab, gap, height-.001), .002)
        if name == "StandbyDisplay":
            # The instrument projects beyond the mounting sheet on a
            # shallow square shoulder. Leave its recessed lit rectangle alone.
            part("AnodizedBlack", "Shoulder").box(
                rim + .0026 * Y, (width - .001, .0054, height - .001), .002, 4, bevel=.0004
            )
        if "lit_mm" in unit:
            display(assembly, path, unit, width, height)
        if name == "MainDisplay":
            for i in (-1, 1):
                for j in (-1, 1):
                    p = i * (width / 2 - .006) * X + j * (height / 2 - .006) * Z
                    retaining_screw(part, p - BEZEL * Y, -Y, .0024, seated=True)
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
            # Plunger centres (mm), independently sighted in 0394, 0408 and
            # 0410. The nut beds against the curved metal behind each cap.
            upper = ((-467.66, 597.84, 40.47), (-448.34, 597.69, 40.74), (-428.8, 597.58, 40.77),
                     (-408.29, 597.51, 41.14))
            lower = ((-468.65, 597.91, 9.67), (-449.11, 598.1, 9.28), (-428.72, 598.28, 9.64),
                     (-407.83, 598.66, 9.16), (-387.58, 598.46, 8.89), (-367.49, 598.6, 8.82),
                     (-346.68, 599.59, 8.81), (-326.43, 600.01, 8.74), (-305.39, 600.45, 8.64),
                     (-284.68, 600.56, 8.56))
            face = MM * np.array((lower if row else upper)[i])
            x, _, height = face
            c = np.array([x, panel_sheet.FRONT + panel_sheet.setback(x, height), height])
            # Six dark flats and a turned bright arris around the socket.
            collar = part("SteelNut", "Brushed")
            panel_metal.lock_ring(part("TurnedSteel", "Lock/SeatKnurls"), c, i)
            # The nut's flats lie almost parallel to the tape. The sleeve
            # steps out ahead of the hex, leaving only the corners exposed.
            phi = np.arange(6) * np.pi / 3 + (.04, -.09, .12)[i % 3]
            hexagon = np.outer(np.cos(phi), X) + np.outer(np.sin(phi), Z)
            part("BluedSteel").loft([c - d*Y + r*hexagon for d, r in (
                (.0008, .00755), (.0038, .00755), (.00435, .00695))])
            collar.loft([c - d*Y + r*hexagon for d, r in (
                (.00366, .00743), (.00391, .00741), (.00418, .00717), (.00418, .0069))], True)
            collar.revolve(c, -Y, [(.0038, .0065), (.0042, .00655),
                                   (.0046, .00628), (.005, .00636),
                                   (.00522, .0056), (.004, .0051)], 14, True)
            # In 0408 the digits are recessed in a rounded lip. The narrow
            # moving plunger ends where it enters the larger fixed barrel.
            reach = c[1] - face[1]
            moving, joints = switchgear.breaker(assembly, switchgear.GLASS[row][i], c, .0051)
            moving("BreakerCap", "Cap").revolve(face, Y, [
                (.00012, .00335), (-.00038, .00380), (-.00046, .00430), (.00009, .00483),
                (.00076, .00497), (.00181, .00441),
                (reach - .0051, .00441)], 20)
            collar.revolve(c, -Y, [(.0044, .00567), (.00546, .00563),
                                    (.00586, .00531), (.00586, .00447)], 16, seated=True)
            path = panel.FASCIA + f"/Breakers/Row{row}/Button{i}"
            assembly.display(path, face - .00018 * Y, .0057, .0061, str(amp))
            switchgear.attach(assembly, path, joints)
            assembly.uvs[path] = legend_uvs(.044, .06)
            if title:
                breaker_legend(assembly, path, title, row, i)


def breaker_legend(assembly, path, title, row, i):
    """0394 and 0408. The strip spacing changes between COM2 and GPS1."""
    upper = ((-468.05, 14), (-450, 14), (-430.59, 13), (-410.74, 15))
    lower = ((-471.43, 20.7), (-450.69, 16), (-429.78, 21.3), (-408.94, 18.38),
             (-386.54, 17.84), (-365.8, 18), (-343.43, 18.14), None, (-306.40, 42.27))
    x, width = (upper if row == 0 else lower)[i]
    z = .02655 if not row else MM * (-5.67 + .0046 * (x + 470))
    if row and i >= 6:
        z -= .0003
    text = "-- SPARES --" if title == "SPARES" else title
    name = path + "Label"
    # The lettering follows the bend in the tape. A flat XPDR tile
    # cuts through the carrier at the X in the oblique 0408 view.
    points = []
    for u, v in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
        sx = (x + .5 * u * width) * MM
        sy = panel_sheet.FRONT + panel_sheet.setback(sx, z)
        points.append((sx, sy - .00092, z + .004*v))
    assembly.meshes[name].add(points, [(0, 1, 2), (0, 2, 3)])
    assembly.metadata[name] = "HardRubber", "display_surface", (), text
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
        stations = (-486, -452, -395, -360, -329, -279.1, -278.15) if row else (-480, -401)
        profile = []
        for station in stations:
            sx = station * MM + .0019
            sy = panel_sheet.FRONT + panel_sheet.setback(sx, z) - .00023
            sz = z + (.0049 * (sx + .471) if row else 0.)
            profile.append([(sx, sy + a, sz + b) for a, b in
                            [(-.00036, -.00545), (-.00019, -.0058), (.00045, -.0058),
                             (.00045, .0058), (-.00019, .0058), (-.00036, .00545)]])
        strip.loft(profile)

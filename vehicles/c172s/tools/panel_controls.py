"""Avionics stack, lower switch panel, sculpted yokes, pedestal controls and pedals."""

import numpy as np
from switch_panel import washer
from surfaces import (
    X,
    Y,
    Z,
    catmull_rom,
    knurl_grip,
    retaining_screw,
    rounded,
    smooth_curve,
)


def dual_knurled_knob(part, base, outer_r=0.0086, inner_r=0.0056):
    """Bendix/King-style dual-concentric diamond-knurled radio tuning knob."""
    p = np.asarray(base, dtype=float)
    part("AnodizedBlack").bar(p + 0.004 * Y, p, outer_r * 1.06, 20)
    knurl_grip(part("HardRubber"), p, -Y, outer_r, 0.0105, teeth=22, rows=3, depth=0.00042)
    part("AnodizedBlack").bar(p - 0.0105 * Y, p - 0.0125 * Y, inner_r * 1.12, 20)
    knurl_grip(part("HardRubber"), p - 0.0125 * Y, -Y, inner_r, 0.0095, teeth=18, rows=3, depth=0.00038)
    part("Chrome").revolve(
        p - 0.022 * Y,
        -Y,
        [(0.0, inner_r * 0.92), (0.0008, inner_r * 0.84), (0.0011, inner_r * 0.40)],
        18,
    )
    part("Selector").box(p - 0.023 * Y + inner_r * 0.45 * Z, (0.0010, 0.0008, 0.0032))


def rotary_selector(part, base, radius=0.0088, length=0.015):
    """Fluted rotary mode selector with sculpted pointer ridge (transponder / audio)."""
    p = np.asarray(base, dtype=float)
    part("AnodizedBlack").bar(p + 0.003 * Y, p - 0.002 * Y, radius * 1.12, 20)
    knurl_grip(part("HardRubber"), p - 0.002 * Y, -Y, radius, length * 0.62, teeth=18, rows=2, depth=0.00036)
    part("Yoke").box(
        p - (0.002 + length * 0.72) * Y,
        (radius * 0.52, length * 0.65, radius * 2.15),
        0.0018,
        3,
        bevel=0.0008,
    )
    part("Selector").box(
        p - (0.002 + length * 1.04) * Y + radius * 0.48 * Z,
        (0.0014, 0.0010, radius * 0.85),
        0.0004,
    )


def bezel_window(part, center, width, height):
    """Recessed dark avionics gas-discharge display bezel frame."""
    c = np.asarray(center, dtype=float)
    part("DisplayOff").box(c + 0.0012 * Y, (width, 0.004, height), 0.002, 2)
    t = 0.0022
    for dz in (-1, 1):
        part("AnodizedBlack").box(
            c + dz * (height * 0.5 + t * 0.4) * Z - 0.0004 * Y, (width + 2 * t, 0.0042, t), 0.0006
        )
    for dx in (-1, 1):
        part("AnodizedBlack").box(
            c + dx * (width * 0.5 + t * 0.4) * X - 0.0004 * Y, (t, 0.0042, height + 2 * t), 0.0006
        )


def radio_stack(assembly, part, fascia, radios):
    """Powered NAV/COM heads, ADF, DME and marker lamps among Bendix/King avionics trays."""
    x = 0.088
    part("HardRubber").box((x, 0.606, 0.135), (0.172, 0.016, 0.322), 0.005, 3)
    z = 0.292
    powered = dict(zip((2, 3, 4, 5, 6), radios, strict=True))
    for row, h in enumerate((0.034, 0.058, 0.052, 0.052, 0.035, 0.040, 0.041)):
        z -= h / 2
        part("Radio").box((x, 0.594, z), (0.165, 0.017, h - 0.0022), 0.003, 3, bevel=0.0014)
        # Tray-lock hex holes on left/right edges.
        for side in (-1, 1):
            part("HardRubber").bar(
                (x + side * 0.078, 0.587, z + h * 0.25),
                (x + side * 0.078, 0.5848, z + h * 0.25),
                0.0018,
                8,
            )
        receiver = powered.get(row)
        if receiver:
            screen = fascia + f"/Radios/{receiver.capitalize()}"
            # The transponder's window shares its tray with the reply jewel and the IDT key.
            width = 0.099 if row == 5 else 0.117
            shift = 0.002 if row == 5 else 0.005
            assembly.display(screen, (x - shift, 0.581, z + h * 0.163), width, width * 0.12)
            assembly.instruments[screen] = {"profile": "nav-radio", "receiver": receiver}
        if row in (2, 3):
            assembly.display(
                fascia + f"/Placards/Receiver{row - 1}",
                (x + 0.044, 0.584, z - h * 0.25),
                0.021,
                0.009,
                receiver,
            )
        elif row == 1:
            label = "GPS   NAV   COM"
            assembly.display(
                fascia + f"/Placards/Radio{row}",
                (x - 0.005, 0.581, z + h * 0.160),
                0.076,
                0.009,
                label,
            )

        if row == 0:
            # KMA 26 audio panel: O/M/I marker lamps, audio buttons, ICS & rotary selector.
            lamps = fascia + "/Radios/MarkerLamps"
            assembly.display(lamps, (x - 0.068, 0.5850, z), 0.023, 0.023)
            assembly.instruments[lamps] = {"profile": "marker-lamps"}
            for i in range(8):
                bx = x - 0.046 + 0.0112 * i
                for hz in (-0.0065, 0.0065):
                    part("HardRubber").box((bx, 0.583, z + hz), (0.0088, 0.0065, 0.0085), 0.0014, 2, bevel=0.0006)
                    part("Selector").box((bx, 0.5795, z + hz), (0.0046, 0.0008, 0.0012))
                part("AmberJewel" if i < 4 else "RedJewel").bar(
                    (bx, 0.585, z + 0.013), (bx, 0.5834, z + 0.013), 0.0013, 8
                )
            rotary_selector(part, (x + 0.064, 0.585, z), 0.0078, 0.013)
        elif row in (2, 3):
            # Dual KX 155A NAV/COM: framed display, COM/NAV swap buttons, dual knurled knobs.
            bezel_window(part, (x - 0.005, 0.584, z + h * 0.163), 0.122, h * 0.45)
            # Horizontal engraved divider groove below display.
            part("HardRubber").box((x, 0.5852, z - 0.002), (0.156, 0.0012, 0.0012))
            for bx in (x - 0.036, x + 0.016):
                part("AnodizedBlack").box((bx, 0.584, z - h * 0.255), (0.016, 0.004, 0.010), 0.0014, 2)
                part("Yoke").box((bx, 0.581, z - h * 0.255), (0.013, 0.0065, 0.0075), 0.0012, 2, bevel=0.0006)
                part("Selector").box((bx, 0.5775, z - h * 0.255), (0.0072, 0.0008, 0.0013))
            # Small left/right volume & ident pull knobs clear of the live display window.
            for dx_v in (-0.0745, 0.0685):
                vp = np.array([x + dx_v, 0.585, z + h * 0.20])
                knurl_grip(part("HardRubber"), vp, -Y, 0.0035, 0.010, teeth=14, rows=2, depth=0.00028)
                part("Chrome").bar(vp - 0.010 * Y, vp - 0.0108 * Y, 0.0026, 12)
            for side in (-1, 1):
                dual_knurled_knob(part, (x + side * 0.065, 0.586, z - h * 0.22), 0.0080, 0.0052)
        elif row == 5:
            # KT 76C transponder: squawk window, numeric keypad (0-7), IDT/VFR, mode rotary.
            bezel_window(part, (x - 0.002, 0.584, z + h * 0.17), 0.104, h * 0.44)
            rotary_selector(part, (x - 0.066, 0.585, z - 0.002), 0.0082, 0.014)
            part("AmberJewel").revolve(
                (x + 0.064, 0.584, z + h * 0.17),
                -Y,
                [(0, 0.0032), (0.0012, 0.0028), (0.0022, 0.0012)],
                14,
            )
            for i in range(8):
                bx = x - 0.044 + 0.0112 * i
                part("Yoke").box((bx, 0.5815, z - h * 0.255), (0.0090, 0.0068, 0.0080), 0.0012, 2, bevel=0.0006)
                part("Selector").box((bx, 0.5778, z - h * 0.255), (0.0040, 0.0008, 0.0012))
            for idx, bx in enumerate((x + 0.052, x + 0.066)):
                part("HardRubber").box((bx, 0.5815, z - h * 0.255), (0.011, 0.007, 0.008), 0.0012, 2)
                part("AmberJewel" if idx == 0 else "Selector").box(
                    (bx, 0.5778, z - h * 0.255), (0.005, 0.0008, 0.0015)
                )
        else:
            # GPS (row 1), ADF (row 4), DME (row 6).
            bezel_window(part, (x - 0.005, 0.584, z + h * 0.163), 0.122, h * 0.46)
            for i in range(6):
                bx = x - 0.039 + 0.015 * i
                part("Yoke").box((bx, 0.5815, z - h * 0.255), (0.011, 0.007, 0.0075), 0.0014, 2, bevel=0.0006)
                part("Selector").box((bx, 0.5778, z - h * 0.255), (0.0055, 0.0008, 0.0012))
            for side in (-1, 1):
                dual_knurled_knob(part, (x + side * 0.066, 0.586, z - 0.007), 0.0084, 0.0054)
        z -= h / 2


def yoke(assembly, fixed, side, column_travel, wheel_turn):
    """Sculpted horns, centre pad and switches on the existing column and roll joints."""
    name = "Pilot" if side == -1 else "Copilot"
    x = -0.232 if side == -1 else 0.268
    center = np.array([x, 0.365, 0.049])
    joints = [
        ("pitch", center, -Y, column_travel, True),
        ("roll", center, Y, wheel_turn, False),
    ]
    group = assembly.group("Cabin/Controls/" + name, "cockpit_control", joints)
    wheel = group("BlackGloss", "ControlWheel")

    fixed("Alloy").revolve((x, .607, .049), -Y,
                           [(0, .023), (.004, .023), (.034, .017), (.036, .016),
                            (.036, .0135), (0, .0135)], 36, True)
    for u in (-.015, .015):
        for v in (-.020, .020):
            washer(fixed, x + u, .049 + v, .0036)
    group("BluedSteel", "Chrome").bar(center, center + .314 * Y, .0125, 32)
    # Corrugated loom translates with the column. Its straight tail slides
    # through the sheet grommet as a rigid approximation of flexure.
    slide = assembly.group("Cabin/Controls/" + name, "cockpit_control", joints[:1])
    fixed("Retainer").bar((x, .609, .006), (x, .604, .006), .0115, 24)
    slide("Alloy", "ColumnLoom").sweep(
        smooth_curve([(x, .375, .026), (x, .390, -.003), (x, .452, -.024),
                      (x, .506, -.009), (x, .532, .006), (x, .683, .006)], 241),
        .0087 + .0011 * np.cos(np.arange(241) * np.pi / 2), X, 12)

    # Six flats with short radiused transitions, a broad waist and a
    # smaller lower landing. The pad rolls over the front of the casting.
    vertices = np.array([(24, 59), (-24, 59), (-41, -19),
                         (-25, -57), (25, -57), (41, -19)]) * .001
    rim = []
    for a, b, c in zip(np.roll(vertices, 1, 0), vertices, np.roll(vertices, -1, 0)):
        for t in np.linspace(0, 1, 5):
            rim.append(b + .14 * ((a - b) * (1 - t)**2 + (c - b) * t**2))
    u, v = np.array(rim).T
    shield = np.outer(u, X) + np.outer(v, Z)
    wheel.loft([center + y * Y + r * shield for y, r in
                ((.035, .61), (.013, .94), (-.014, .98), (-.018, .95))])
    group("HubLeather").loft([center + y * Y + r * shield for y, r in
                              ((-.016, .97), (-.020, 1), (-.045, 1),
                               (-.052, .956), (-.056, .895), (-.057, .84))])
    for hand in (-1, 1):
        cap, normal, tangent = horn(wheel, center, hand)
        if hand == -1 and side == -1:
            for sign in (-1, 1):
                rocker = cap + .0065 * sign * X + .003 * normal
                group("HardRubber").box(rocker, (.012, .008, .026), .002, 3,
                                        (X, -normal, tangent), .001)
                for shift in (-.009, .009):
                    q = rocker + shift * tangent + .004 * normal
                    group("Charcoal").box(q, (.011, .003, .005), .001, 3, (X, -normal, tangent))
            # A steel tab carrying the red disconnect next to the centre pad.
            tab = center - .048 * X - .028 * Y + .008 * Z
            group("Yellow").box(tab, (.028, .003, .053), .003, 3, bevel=.001)
            group("Chrome", "DisconnectCollar").bar(tab + .012 * Z, tab + .012 * Z - .006 * Y, .007)
            group("Red").bar(tab + .012 * Z - .006 * Y, tab + .012 * Z - .012 * Y, .0058)
            label = "Cabin/Controls/Pilot/DisconnectLabel"
            assembly.display(label, tab - .002 * Y - .002 * Z, .017, .012, "A/P\nDISC")
            assembly.metadata[label] = "HardRubber", "display_surface", joints, "A/P\nDISC"
        else:
            group("Yoke", "CapPlates").box(cap + .0009 * normal, (.032, .002, .034),
                                           .004, 4, (X, -normal, tangent), .0006)


def horn(wheel, center, hand):
    """Bar to palm swell. Rotate the section into the bend, then slope the cap."""
    loops = []
    # mm from the column, section angle, fore/aft depth and width.
    for x, y, z, bend, slope, depth, width in (
        (19, -7, -39, 0, 0, 39, 26), (47, -9, -43, 0, 0, 36, 21),
        (94, -12, -43, 0, 0, 34, 20), (108, -13, -42, 10, 0, 34, 21),
        (116, -14, -39, 34, 0, 33, 23), (122, -15, -32, 62, 0, 33, 25),
        (124, -16, -24, 80, 0, 32, 26), (126, -17, -12, 90, 0, 33, 26),
        (129, -18, 10, 90, 0, 36, 29), (131, -20, 24, 90, 0, 37, 32),
        (133, -23, 31, 90, 4, 32, 31), (134, -24, 36, 90, 8, 32, 32),
        (135, -22, 45, 90, 21, 42, 39), (135, -21, 54, 90, 30, 45, 42),
        (135, -21, 63, 90, 32, 44, 41), (135, -22, 66, 90, 32, 39, 36),
    ):
        b, a = np.radians([bend, slope])
        cap = center + .001 * np.array([hand * x, y, z])
        tangent = Y * np.cos(a) + Z * np.sin(a)
        across = hand * Z * np.cos(b) - X * np.sin(b)
        u, v = rounded(.001 * depth, .001 * width, .0048, 4).T
        loops.append(cap + np.outer(u, tangent) + np.outer(v, across))
    wheel.loft(loops)
    return cap, np.cross(X, tangent), tangent


def trim_scale(assembly, fixed, fascia, trim_pointer_m):
    """The indicator and ribbed wheel sit to the left of the microphone."""
    fixed("HardRubber").box((-.045, .538, -.247), (.009, .006, .129), .004, 3)
    for i in range(-5, 6):
        fixed("Selector").box((-.047, .534, -.247 + i * .011), (.004, .001, .0012))
    for name, text, z in (("Up", "NOSE\nUP", -.326), ("Down", "NOSE\nDOWN", -.166)):
        assembly.display(fascia + "/Placards/Trim" + name, (-.044, .538, z), .021, .012, text)
    assembly.display(fascia + "/Placards/Takeoff", (-.057, .538, -.247), .006, .030, "T\nA\nK\nE\nO\nF\nF")
    # The 172S adds positive pitch trim to positive trailing-edge-down elevator.
    pointer = assembly.group(
        "Cabin/Controls/TrimPointer",
        "cockpit_control",
        [("trim_elevator", (0, 0, 0), -Z, trim_pointer_m, True)],
    )
    pointer("Selector").box((-.045, .530, -.247), (.012, .011, .004), 0.0024, 3, bevel=0.001)


def controls(assembly, fixed, fascia, power_travel, flap_step, trim_pointer_m, trim_turn):
    """Throttle, vernier mixture, slotted flap selector, trim wheel and floor fuel selector."""
    for x, channel, finish in ((0.028, "throttle_left", "Yoke"), (0.095, "mixture_left", "Red")):
        center = np.array([x, 0.493, -0.064])
        group = assembly.group(
            "Cabin/Controls/" + channel,
            "cockpit_control",
            [(channel, center, Y, power_travel, True)],
        )
        # The origins and the whole 62 mm slide are shared with the old
        # mechanism. Leave some bright shaft between grip and barrel at full in.
        mount = np.array([x, .596, -.064])
        fixed("Alloy").revolve(mount, -Y, [(0, .016), (.006, .016), (.008, .014)], 6)
        fixed("Brushed").revolve(mount, -Y, [(.007, .0125), (.033, .0125), (.036, .014)])
        knurl_grip(fixed("Alloy"), mount - .035 * Y, -Y, .014, .006, teeth=36, rows=2)
        grip = center - .039 * Y
        group("Chrome").bar(grip, mount, .0044, 24)
        if finish == "Yoke":
            group("Alloy", finish).revolve(grip, Y, [
                (-.025, .014), (-.024, .0165), (-.021, .0187), (-.017, .0195),
                (-.011, .0193), (-.006, .0173), (-.002, .012), (.002, .009), (.014, .008)
            ], 44)
        else:
            group(finish).revolve(grip, Y, [
                (-.025, .014), (-.023, .018), (-.007, .018), (0, .012), (.009, .010),
                (.024, .010), (.026, .009)
            ], 36)
            for i in range(12):
                a = i * np.pi / 6
                radial = X * np.cos(a) + Z * np.sin(a)
                group(finish).box(grip + .018 * radial - .015 * Y, (.006, .016, .005),
                                  .0015, 3, (radial, Y, np.cross(radial, Y)), .001)
            group("Alloy", "Nylon").revolve(
                grip - .025 * Y, -Y, [(0, .0102), (.004, .010), (.005, .009)], 28)

    fixed("AnodizedBlack").box((.191, .592, -.070), (.043, .008, .077), .004, 3)
    fixed("HardRubber").box((.191, .586, -.070), (.009, .005, .075), .003, 3)
    fixed("Blue").box((.187, .583, -.047), (.004, .001, .022))
    fixed("Ivory").box((.187, .583, -.081), (.004, .001, .046))
    for i in range(4):
        z = -.037 - i * flap_step
        assembly.display(fascia + f"/Placards/Flap{i}", (.179, .587, z), .010, .006, str(10 * i))
        fixed("Ivory").box((.184, .586, z), (.003, .002, .001))
    assembly.display(fascia + "/Placards/Flaps", (.191, .594, -.119), .048, .014, "AVOID SLIPS WITH\nFLAPS EXTENDED")
    flap = assembly.group(
        "Cabin/Controls/Flap", "cockpit_control",
        [("flap_selector", (0, 0, 0), -Z, flap_step, True)],
    )
    flap("Chrome").bar((.191, .591, -.037), (.191, .552, -.037), .003, 14)
    flap("Ivory", "Selector").box((.200, .549, -.037), (.041, .029, .011), .005, 4, bevel=.003)
    fixed("Crackle").box((.020, .599, -.311), (.178, .118, .344), .013, 5, bevel=.007)
    wheel = np.array([-.025, .595, -.245])
    trim = assembly.group(
        "Cabin/Controls/Trim",
        "cockpit_control",
        [("trim_elevator", wheel, X, trim_turn, False)],
    )
    fixed("HardRubber", "TrimSlot").box((-.025, .539, -.245), (.020, .004, .178), .009, 4)
    trim("Yoke").revolve(wheel, X, [(-.006, .089), (-.006, .093), (-.004, .096),
                                     (.004, .096), (.006, .093), (.006, .089)], 72, True)
    trim("Yoke").bar(wheel - .0045 * X, wheel + .0045 * X, .091, 72)
    for a in np.arange(28) * (2 * np.pi / 28):
        p = wheel + .096 * (np.cos(a) * Y + np.sin(a) * Z)
        trim("HardRubber").revolve(p, X, [(.007 * np.sin(t), .007 * np.cos(t))
                                         for t in np.linspace(-1.40, 1.40, 9)], 12)
    trim_scale(assembly, fixed, fascia, trim_pointer_m)

    pedestal(assembly, fixed, fascia)


def pedestal(assembly, fixed, fascia):
    """Microphone clip, coiled lead, ashtray, shutoff and selector on the floor plinth."""
    p = np.array([.068, .517, -.235])
    fixed("HardRubber").box(p + .014 * Y, (.048, .021, .060), .005, 3)
    for side in (-1, 1):
        fixed("HardRubber").box(p + side * .021 * X - .017 * Z, (.005, .024, .043), .002, 3, bevel=.001)
    fixed("BlackGloss", "Microphone").loft([
        p + z * Z + np.outer(u, X) + np.outer(v, Y)
        for z, w, d in ((-.061, .025, .015), (-.058, .030, .021), (.005, .029, .020),
                        (.037, .038, .025), (.058, .039, .025), (.062, .035, .021))
        for u, v in [rounded(w, d, .004, 3).T]
    ])
    fixed("Retainer").box(p - .014 * Y - .042 * Z, (.041, .006, .010), .003, 3, bevel=.001)
    fixed("Retainer").box(p - .011 * Y - .026 * Z, (.020, .003, .055), .005, 3)
    for dz in np.linspace(.006, .046, 14):
        fixed("Charcoal").bar(p - .013 * X - .012 * Y + dz * Z, p + .013 * X - .012 * Y + dz * Z, .001, 8)
    fixed("HardRubber").box(p - .011 * Y + .050 * Z, (.030, .004, .009), .002, 3)
    # The lead hangs below the handpiece and turns back up to the jack on its right.
    curve = smooth_curve([(.068, .517, -.293), (.068, .513, -.355), (.075, .51, -.383),
                          (.122, .516, -.400), (.158, .525, -.379), (.165, .53, -.310),
                          (.16, .534, -.212), (.143, .543, -.168), (.108, .55, -.157)], 1200, samples_per_seg=240)
    u = np.linspace(0, 1, len(curve))
    end = np.minimum(u - .17, .79 - u)
    turns = np.cumsum(np.clip(end / .055, 0, 1))
    theta = turns * (2 * np.pi * 41 / turns[-1])
    radius = .004 * (1 + np.cos(np.pi * np.clip(-end / .15, 0, 1)))
    tangent = np.gradient(curve, axis=0)
    side = np.cross(tangent, Y)
    side /= np.linalg.norm(side, axis=1, keepdims=True)
    cable = curve + (radius * np.sin(theta))[:, None] * Y + (radius * np.cos(theta))[:, None] * side
    # Transport the cross section around the helix. A fixed guide flips
    # the mesh each time a turn of the lead becomes parallel to it.
    directions = np.gradient(cable, axis=0)
    directions /= np.linalg.norm(directions, axis=1, keepdims=True)
    guide = X
    guides = []
    for axis in directions:
        guide = guide - (guide @ axis) * axis
        guide /= np.linalg.norm(guide)
        guides.append(guide)
    fixed("BlackGloss").sweep(cable, .0021, guides, 9)
    fixed("Chrome").bar((.106, .55, -.157), (.119, .55, -.157), .006)
    ignition = (
        "THIS AIRCRAFT IS EQUIPPED WITH AN\nELECTRONIC IGNITION SYSTEM THAT\n"
        "REQUIRES CONTINUOUS ELECTRICAL POWER"
    )
    for name, text, x, z, w, h in (
        ("Ignition", ignition, .017, -.159, .087, .023),
        ("Jack", "MIKE\nJACK", .089, -.155, .023, .012),
        ("Category", "Normal Category", .020, -.348, .118, .017),
        ("Utility", "Utility Category", .020, -.369, .118, .017),
        ("Shutoff", "FUEL SHUTOFF\nPULL OFF", .069, -.426, .042, .013),
    ):
        assembly.display(fascia + "/Placards/" + name, (x, .539, z), w, h, text)
    fixed("Retainer").box((-.013, .534, -.410), (.074, .013, .039), .006, 4, bevel=.003)
    fixed("Charcoal").box((-.013, .527, -.410), (.068, .004, .032), .004)
    fixed("Brushed").bar((-.033, .524, -.425), (.007, .524, -.425), .0016)
    fixed("Chrome").bar((.069, .542, -.405), (.069, .512, -.405), .005)
    fixed("Red").bar((.069, .525, -.405), (.069, .506, -.405), .0115)
    fixed("Nylon").bar((.069, .506, -.405), (.069, .505, -.405), .005)
    selector(assembly, fixed, fascia)


def selector(assembly, fixed, fascia):
    """The white lever and its plate sit just above the floor in 0395 and 0406."""
    fuel = np.array([.020, .429, -.435])
    angle = np.radians(9)
    along = Y * np.cos(angle) + Z * np.sin(angle)
    normal = np.cross(X, along)
    axes = (X, normal, -along)
    # Vertical foot walls, with a sloped rolled landing around the plate.
    u, v = rounded(.188, .232, .014, 6).T
    rim = fuel + np.outer(u, X) + np.outer(v, along)
    base = rim.copy()
    base[:, 2] = -.482
    fixed("Crackle", "SelectorFoot").loft([base, rim - .005 * Z, fuel + .96 * (rim - fuel)])
    fixed("AnodizedBlack", "SelectorPlate").box(fuel, (.167, .006, .176), .012, 5, axes, .002)
    lever = fixed("Ivory", "FuelPointer")
    lever.bar(fuel + .003 * normal, fuel + .021 * normal, .014, 32)
    lever.loft([fuel + .012 * normal + d * along + np.outer(a, X) - np.outer(b, normal)
                for d, w, h in ((-.052, .019, .012), (-.050, .022, .015),
                                (-.011, .022, .015), (.011, .020, .014), (.052, .006, .009))
                for a, b in [rounded(w, h, .002, 3).T]])
    fixed("Brushed").revolve(fuel, normal, [(.020, .009), (.022, .009), (.023, .007)])
    fixed("Retainer").bar(fuel + .023 * normal, fuel + .0235 * normal, .004, 18)
    fixed("HardRubber").bar(fuel + .041 * along + .017 * normal,
                            fuel + .049 * along + .017 * normal, .002, 8, tip=.0004)
    track = fixed("Ivory", "SelectorTrack")
    for side in (-1, 1):
        for y in (-.012, .012):
            track.box(fuel + .031 * side * X + y * along + .0033 * normal, (.038, .0006, .003), axes=axes)
        track.box(fuel + .050 * side * X + .0033 * normal, (.003, .0006, .025), axes=axes)
        track.box(fuel + .013 * side * X + .033 * along + .0033 * normal, (.003, .0006, .043), axes=axes)
    track.box(fuel + .054 * along + .0033 * normal, (.028, .0006, .003), axes=axes)
    legends = ((-.066, 0, "LEFT"), (0, .068, "BOTH"), (.066, 0, "RIGHT"),
               (.052, .042, "FUEL\nSELECTOR"), (-.052, .042, "TAKEOFF\nLANDING"))
    for i, (x, y, text) in enumerate(legends):
        name = fascia + f"/Placards/Fuel{i}"
        assembly.display(name, np.zeros(3), .026, .012, text)
        mesh = assembly.meshes[name]
        points = mesh.points[0]
        points[:] = (fuel + .0034 * normal + np.outer(points[:, 0] + x, X)
                     + np.outer(points[:, 2] + y, along))
        mesh.normals[0][:] = normal
    for sign in (-1, 1):
        for other in (-1, 1):
            retaining_screw(fixed, fuel + .074 * sign * X + .078 * other * along + .003 * normal,
                            normal, .003)


def pedals(assembly, pedal_travel):
    """Dual rudder & toe-brake pedals with cast frame, hinge bar and anti-slip treads."""
    for side in (-1, 1):
        name = "Left" if side < 0 else "Right"
        pedal = assembly.group(
            "Cabin/Controls/" + name + "Pedals",
            "cockpit_control",
            [("yaw", (0, 0, 0), Y, pedal_travel * side, True)],
        )
        for pilot in (-0.232, 0.268):
            center = np.array([pilot + side * 0.067, 0.657, -0.308])
            angle = np.radians(16)
            up = np.cos(angle) * Z - np.sin(angle) * Y
            aft = np.cross(X, up)
            axes = (X, -aft, up)
            pedal("Scuffed", "Charcoal").box(center, (.105, .018, .162), .014, 5, axes, .004)
            pedal("BluedSteel").bar(center + .012 * Y, center + .094 * Y - .178 * Z, .014, 16)
            for dx in (-.032, 0, .032):
                for dz in (-.028, .000, .028, .056):
                    p = center + dx * X + dz * up + .010 * aft
                    pedal("Retainer", "WornEdges").box(p, (.029, .005, .025), .0035, 3, axes, .0012)
                    pedal("Scuffed", "Pads").box(p + .003 * aft, (.025, .004, .021), .003, 3, axes, .001)
            p = center - .061 * up + .012 * aft
            pedal("Scuffed", "Heel").box(p, (.102, .027, .039), .009, 5, axes, .007)
            for z in (-.011, -.001, .009):
                pedal("Tread", "HeelRibs").box(p + z * up + .014 * aft, (.094, .005, .005),
                                               .002, 3, axes, .001)

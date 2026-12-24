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

    # Metal sleeve and the four nylon washers at the shaft flange.
    fixed("Retainer").revolve((x, .607, .049), -Y,
                              [(0, .023), (.004, .023), (.006, .021), (.037, .020), (.039, .018)], 32)
    for u in (-.015, .015):
        for v in (-.020, .020):
            washer(fixed, x + u, .049 + v, .0036)

    # Polished chrome control column shaft.
    group("Chrome").bar(center, center + 0.292 * Y, 0.0125, 24)

    # Multi-station sculpted center hub pad (smoothly tapered housing + padded front face).
    hub_stations = (
        (-0.058, 0.046, 0.068, 0.014),
        (-0.055, 0.055, 0.084, 0.016),
        (-0.049, 0.064, 0.102, 0.018),
        (-0.036, 0.072, 0.116, 0.020),
        (-0.008, 0.075, 0.118, 0.022),
        (0.018, 0.068, 0.104, 0.022),
        (0.032, 0.052, 0.072, 0.020),
    )
    hub_loops = []
    for dy, w, h, r in hub_stations:
        sec = rounded(w, h, r, 5)
        hub_loops.append(center + dy * Y + np.outer(sec[:, 0], X) - np.outer(sec[:, 1], Z))
    group("HubLeather").loft(hub_loops)

    # Smooth centripetal Catmull-Rom organic horns with ergonomic oval grip + thumb pads.
    horn_knots = [
        (0.020, -0.040),
        (0.058, -0.046),
        (0.102, -0.046),
        (0.130, -0.041),
        (0.138, -0.033),
        (0.138, -0.016),
        (0.130, 0.010),
        (0.117, 0.038),
        (0.111, 0.052),
    ]
    smooth_horn = smooth_curve(horn_knots, 29, samples_per_seg=8)
    s_param = np.linspace(0.0, 1.0, len(smooth_horn))
    radii = (
        1.16
        - 0.22 * np.sin(np.clip(s_param / 0.65, 0.0, 1.0) * np.pi)
        + 0.16 * np.clip((s_param - 0.62) / 0.38, 0.0, 1.0) ** 1.5
    )
    grip_sec = rounded(0.031, 0.029, 0.0115, 5)
    for hand in (-1, 1):
        # Slight aft ergonomic sweep along the horn tips.
        y_sweep = -0.014 - 0.008 * np.sin(s_param * np.pi)
        path = [
            center + dx * hand * X + y_s * Y + h * Z
            for (dx, h), y_s in zip(smooth_horn, y_sweep)
        ]
        wheel.sweep(path, radii, Y, section=grip_sec)
        cap = path[-1] + 0.005 * Z
        wheel.box(cap, (0.044, 0.048, 0.030), 0.012, 4, bevel=0.006)
        if hand == -1 and side == -1:
            rocker = cap - .012 * Y + .014 * Z
            for sign in (-1, 1):
                group("HardRubber").box(rocker + .006 * sign * X, (.011, .019, .010), .002, 3, bevel=.001)
            # A steel tab carrying the red disconnect next to the centre pad.
            tab = center - .048 * X - .028 * Y + .008 * Z
            group("Yellow").box(tab, (.028, .003, .053), .003, 3, bevel=.001)
            group("Chrome").bar(tab + .012 * Z, tab + .012 * Z - .006 * Y, .007)
            group("Red").bar(tab + .012 * Z - .006 * Y, tab + .012 * Z - .012 * Y, .0058)
            label = "Cabin/Controls/Pilot/DisconnectLabel"
            assembly.display(label, tab - .002 * Y - .002 * Z, .017, .012, "A/P\nDISC")
            assembly.metadata[label] = "HardRubber", "display_surface", joints, "A/P\nDISC"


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
        fixed("Chrome").revolve((x, 0.597, -0.064), -Y, [(0, 0.016), (0.006, 0.016), (0.009, 0.014)], 6)
        if finish == "Yoke":
            # Knurled throttle friction lock nut.
            knurl_grip(fixed("Brushed"), (x, 0.588, -0.064), -Y, 0.0152, 0.016, teeth=26, rows=4, depth=0.0005)
        else:
            fixed("Brushed").bar((x, 0.592, -0.064), (x, 0.571, -0.064), 0.0135, 20)
        group("Chrome").bar(center, center + 0.11 * Y, 0.006, 20)
        r = 0.0205 if finish == "Red" else 0.0185
        # Smooth contoured knob profile (32 segments).
        knob_prof = [
            (-0.025, r * 0.72),
            (-0.023, r * 0.90),
            (-0.019, r * 1.00),
            (-0.011, r * 1.00),
            (-0.006, r * 0.92),
            (-0.002, r * 0.68),
            (0.004, r * 0.58),
            (0.010, r * 0.58),
        ]
        group("Nylon" if finish == "Yoke" else finish, finish).revolve(center, Y, knob_prof, 32)
        if finish == "Red":
            # 12 fluted finger lobes + stainless vernier release button.
            for i in range(12):
                a = i * np.pi / 6
                p = center + (X * np.cos(a) + Z * np.sin(a)) * 0.0195
                group(finish).bar(p - 0.020 * Y, p - 0.007 * Y, 0.0024, 8)
            group("Nylon").revolve(
                center - 0.025 * Y,
                -Y,
                [(0, 0.0102), (0.0025, 0.0100), (0.0036, 0.0085), (0.0040, 0.0040)],
                20,
            )
        else:
            group("Nylon").bar(center - .025 * Y, center - .0265 * Y, .0134, 32, tip=.011)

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
    trim("Yoke").bar(wheel - .007 * X, wheel + .007 * X, .096, 64)

    for a in np.arange(40) * (2 * np.pi / 40):
        p = wheel + .095 * (np.cos(a) * Y + np.sin(a) * Z)
        trim("HardRubber").bar(p - 0.0072 * X, p + 0.0072 * X, 0.0036, 8)
    trim_scale(assembly, fixed, fascia, trim_pointer_m)

    pedestal(assembly, fixed, fascia)


def pedestal(assembly, fixed, fascia):
    """Microphone clip, coiled lead, ashtray, shutoff and selector on the floor plinth."""
    p = np.array([.068, .517, -.235])
    fixed("HardRubber").box(p + .014 * Y, (.048, .021, .060), .005, 3)
    for side in (-1, 1):
        fixed("HardRubber").box(p + side * .021 * X - .017 * Z, (.005, .024, .043), .002, 3, bevel=.001)
    fixed("BlackGloss").box(p, (.036, .022, .125), .013, 6, bevel=.006)
    fixed("Retainer").box(p - .011 * Y - .026 * Z, (.020, .003, .055), .005, 3)
    for dz in np.linspace(.006, .046, 14):
        fixed("Charcoal").bar(p - .013 * X - .012 * Y + dz * Z, p + .013 * X - .012 * Y + dz * Z, .001, 8)
    fixed("HardRubber").box(p - .011 * Y + .050 * Z, (.030, .004, .009), .002, 3)
    # The lead hangs below the handpiece and turns back up to the jack on its right.
    curve = smooth_curve([(.068, .517, -.293), (.068, .513, -.355), (.075, .51, -.405),
                          (.130, .516, -.427), (.160, .525, -.412), (.165, .53, -.310),
                          (.16, .534, -.212), (.143, .543, -.168), (.108, .55, -.157)], 1200)
    u = np.linspace(0, 1, len(curve))
    end = np.minimum(u - .17, .79 - u)
    turns = np.cumsum(np.clip(end / .045, 0, 1))
    theta = turns * (2 * np.pi * 44 / turns[-1])
    radius = .0035 * (1 + np.cos(np.pi * np.clip(-end / .12, 0, 1)))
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
    fixed("BlackGloss").sweep(cable, .0015, guides, 8)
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
        ("Shutoff", "FUEL SHUTOFF\nPULL OFF", .069, -.441, .042, .013),
    ):
        assembly.display(fascia + "/Placards/" + name, (x, .539, z), w, h, text)
    fixed("Retainer").box((-.013, .534, -.410), (.074, .013, .039), .006, 4, bevel=.003)
    fixed("Charcoal").box((-.013, .527, -.410), (.068, .004, .032), .004)
    fixed("Brushed").bar((-.033, .524, -.425), (.007, .524, -.425), .0016)
    fixed("Chrome").bar((.069, .542, -.413), (.069, .512, -.413), .005)
    fixed("Red").bar((.069, .525, -.413), (.069, .506, -.413), .0115)
    fixed("Nylon").bar((.069, .506, -.413), (.069, .505, -.413), .005)
    selector(assembly, fixed, fascia)


def selector(assembly, fixed, fascia):
    """The white lever and its plate sit just above the floor in 0395 and 0406."""
    fuel = np.array([.020, .442, -.451])
    fixed("Crackle").box(fuel - .015 * Z, (.183, .202, .030), .012, 5, bevel=.005)
    fixed("AnodizedBlack").box(fuel, (.167, .176, .008), .012, 5, (X, Z, -Y), .002)
    fixed("Ivory").bar(fuel + .004 * Z, fuel + .018 * Z, .015, 24)
    fixed("Ivory").bar(fuel + .011 * Z, fuel + .011 * Z + .049 * Y, .012, 8, tip=.004)
    fixed("Ivory").box(fuel + .011 * Z - .025 * Y, (.021, .047, .014), .004, 4, bevel=.002)
    fixed("Chrome").bar(fuel + .018 * Z, fuel + .020 * Z, .006, 16)
    for side in (-1, 1):
        for y in (-.011, .011):
            fixed("Ivory").box(fuel + (.028 * side, y, .0043), (.029, .002, .0006))
        fixed("Ivory").box(fuel + (.042 * side, 0, .0043), (.002, .022, .0006))
        fixed("Ivory").box(fuel + (.013 * side, .028, .0043), (.002, .034, .0006))
    legends = ((-.061, 0, "LEFT"), (0, .064, "BOTH"), (.060, 0, "RIGHT"),
               (.052, .042, "FUEL\nSELECTOR"), (-.052, .042, "TAKEOFF\nLANDING"))
    for i, (x, y, text) in enumerate(legends):
        name = fascia + f"/Placards/Fuel{i}"
        assembly.display(name, np.zeros(3), .033, .012, text)
        mesh = assembly.meshes[name]
        points = mesh.points[0]
        points[:, [1, 2]] = points[:, [2, 1]]
        points += fuel + (x, y, .0043)
        mesh.normals[0][:] = Z
    for sign in (-1, 1):
        for other in (-1, 1):
            retaining_screw(fixed, fuel + (.074 * sign, .078 * other, .004), Z, .003)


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
            pedal("Tread", "Charcoal").box(center, (0.105, 0.023, 0.162), 0.014, 4, bevel=0.0045)
            pedal("Chrome").bar(
                center - 0.052 * X + 0.072 * Z - 0.008 * Y,
                center + 0.052 * X + 0.072 * Z - 0.008 * Y,
                0.0065,
                14,
            )
            pedal("Forging").bar(center + 0.012 * Y, center + 0.094 * Y - 0.179 * Z, 0.014, 16)
            for dx in (-.036, -.012, .012, .036):
                for dz in (-.021, .014, .049):
                    p = center + dx * X + dz * Z - 0.013 * Y
                    pedal("Charcoal", "WornEdges").box(p, (.022, .006, .030), .0035, 3, bevel=.0012)
                    pedal("HardRubber").box(p - .003 * Y, (.019, .005, .026), .003, 3, bevel=.001)
            for z in (-.066, -.056):
                pedal("Tread", "HeelRibs").bar(center - .051 * X - .013 * Y + z * Z,
                                               center + .051 * X - .013 * Y + z * Z, .004)

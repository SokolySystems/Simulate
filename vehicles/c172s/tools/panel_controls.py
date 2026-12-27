"""Avionics stack, lower switch panel, sculpted yokes, pedestal controls and pedals."""

import numpy as np
from cabin_stations import FLOOR, PANEL_FRAME, to_survey, tread_centre
from switch_panel import legend, washer
import panel_sheet
from surfaces import (
    X,
    Y,
    Z,
    catmull_rom,
    knurl_grip,
    retaining_screw,
    rounded,
    smooth_curve,
    unit,
)


def dual_knurled_knob(part, base, outer_r=0.0086, inner_r=0.0056):
    """Bendix/King-style dual-concentric diamond-knurled radio tuning knob."""
    p = np.asarray(base, dtype=float)
    part("AnodizedBlack").bar(p + 0.004 * Y, p, outer_r * 1.06, 20)
    knurl_grip(part("HardRubber", "Knurls"), p, -Y, outer_r, 0.0105, teeth=22, rows=3, depth=0.00042)
    part("AnodizedBlack").bar(p - 0.0105 * Y, p - 0.0125 * Y, inner_r * 1.12, 20)
    knurl_grip(part("HardRubber", "Knurls"), p - 0.0125 * Y, -Y, inner_r, 0.0095, teeth=18, rows=3, depth=0.00038)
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
    knurl_grip(part("HardRubber", "Knurls"), p - 0.002 * Y, -Y, radius, length * 0.62, teeth=18, rows=2, depth=0.00036)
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
            # Rolled sockets around the recessed tray locks.
            face = (x + side * .078, .5848, z + h * .25)
            part("SteelNut", "TrayRing").revolve(face, -Y, [
                (-.00065, .00245), (.00027, .00214), (.00023, .00154),
                (-.0001, .00154)], 9, True)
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
        # The GPS has no source in this installation. Keep its glass dark.
        radio_controls(assembly, part, fascia, row, x, z, h)
        z -= h / 2


def radio_controls(assembly, part, fascia, row, x, z, h):
    """Build the controls on each radio tray in the analogue stack."""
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
            # Engraved, double-ended frequency transfer arrow.
            mark = np.array([bx, .57748, z - h * .255])
            ink = part("Selector", "TransferMarks")
            ink.bar(mark - .0034 * X, mark + .0034 * X, .00038, 5)
            for sign in (-1, 1):
                tip = mark + sign * .0034 * X
                for up in (-1, 1):
                    ink.bar(tip, tip - sign * .0015 * X + up * .0013 * Z, .00038, 5)
        # Small left/right volume & ident pull knobs clear of the live display window.
        for dx_v in (-0.0745, 0.0685):
            vp = np.array([x + dx_v, 0.585, z + h * 0.20])
            knurl_grip(part("HardRubber", "Knurls"), vp, -Y, 0.0035, 0.010, teeth=14, rows=2, depth=0.00028)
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
            assembly.display(fascia + f"/Placards/Squawk{i}",
                             (bx, .57795, z - h * .255), .0054, .0061, str(i))
        for idx, bx in enumerate((x + 0.052, x + 0.066)):
            part("HardRubber").box((bx, 0.5815, z - h * 0.255), (0.011, 0.007, 0.008), 0.0012, 2)
            assembly.display(fascia + f"/Placards/SquawkMode{idx}",
                             (bx, .57785, z - h * .255), .0099, .0056, ("IDT", "VFR")[idx])
    else:
        # GPS (row 1), ADF (row 4), DME (row 6).
        bezel_window(part, (x - 0.005, 0.584, z + h * 0.163), 0.122, h * 0.46)
        for i in range(6):
            bx = x - 0.039 + 0.015 * i
            part("Yoke").box((bx, 0.5815, z - h * 0.255), (0.011, 0.007, 0.0075), 0.0014, 2, bevel=0.0006)
            part("Selector").box((bx, 0.5778, z - h * 0.255), (0.0055, 0.0008, 0.0012))
        for side in (-1, 1):
            dual_knurled_knob(part, (x + side * 0.066, 0.586, z - 0.007), 0.0084, 0.0054)


def flight_lead(assembly, slide, pitch, wheel_turn, *, swivel=0., gathered=False):
    """Pilot spiral with optional parked drape or swivel angle in radians."""
    # The two fairleads have the same XZ. A turn about their common
    # axis swings the whole loop without stretching it or walking either
    # end across the panel. Only the plain shank slides in the gland.
    axis = np.array([-.231, .536, .015])
    joints = [pitch, ("roll", axis, Y, wheel_turn, False)]
    part = assembly.group("Cabin/Controls/Pilot", "cockpit_control", joints)
    # Path between the sockets at the forward stop (0394). Drop
    # below the breakers before turning back under the casting.
    path = axis + .001 * smooth_curve([
        (0,0,0), (1,-11,-5), (-2,-23,-12), (-6,-45,-19),
        (-17,-66,-29), (-28,-79,-42), (-32,-85,-58),
        (-33.8,-94,-81), (-20,-100,-97), (-9,-102,-102),
        (9,-104,-89), (13,-104,-65), (10,-103,-38),
        (3,-104,-17), (0,-93,0),
    ], 628)
    if gathered:
        # Locked at the back stop, the loose turns lie fore and aft,
        # gathered behind the casting rather than spread across the keys.
        path = axis + .001 * smooth_curve([
            (0,0,0), (1,-12,-5), (-6,-33,-18), (-14,-52,-34),
            (2,-70,-52), (4,-85,-68), (6,-101,-79),
            (17,-114,-83), (28,-116,-75), (26,-115,-52),
            (18,-113,-33), (3,-106,-14), (0,-93,0)], 628)
    # Transport the winding frame through the bend. The open turns
    # expose the back of the same jacket. There is no second white cord.
    tangent = unit(np.gradient(path, axis=0))
    u = np.empty_like(tangent)
    guide = X
    for j, direction in enumerate(tangent):
        guide = unit(guide - np.dot(guide, direction)*direction)
        u[j] = guide
    distance = np.r_[0., np.cumsum(np.linalg.norm(np.diff(path,axis=0),axis=1))]
    free = not (swivel or gathered)
    theta = 2*np.pi*distance/(.0062 if free else .0053)
    radial = u*np.cos(theta[:,None]) + np.cross(tangent,u)*np.sin(theta[:,None])
    # The first two turns neck down into the sliding grommet.
    radius = np.interp(distance, [0., .008, .016], [.00395, .0041, .00470])
    if free:
        radius += np.interp(distance, [0., .015, .062, .206, .245], [0.,0.,.0025,.0025,0.])
    wire = path + radius[:, None] * radial
    if swivel:
        # Rotate the entire winding about the two sockets, including its
        # section frame. Only the hanging position clears the full roll sweep.
        c, s = np.cos(swivel), np.sin(swivel)
        turn = np.array([[c, 0, -s], [0, 1, 0], [s, 0, c]])
        wire = axis + (wire - axis) @ turn
        radial = radial @ turn
    jacket = part("CoilVinyl", "PilotSpiral")
    jacket.sweep(wire, .00198, radial, 8)
    # Use the tube normals at the vertices, independent of the oblique
    # triangles connecting the sections of the helix.
    jacket.normals[0] = unit(jacket.points[0].reshape(-1, 8, 3) - wire[:, None]).reshape(-1, 3)
    boot = slide("Spiral", "ColumnLoom")
    boot.revolve(axis, Y, [(-.009,.0067),(-.003,.0074),(.000,.0061),
                           (.009,.0059),(.145,.0059)], 12)
    hub = path[-1]
    boot.revolve(hub, Z, [(-.007,.007),(.002,.0079),(.009,.0065),(.021,.0065)], 12)
    boot.revolve(hub + .034*Z + .002*X, Y, [
        (-.005,.0129),(-.005,.016),(-.004,.0175),(.004,.0175),
        (.005,.016),(.005,.0129)], 18, True)


def passenger_lead(slide):
    """Close-wound sleeve and smooth sliding tail of the right column in 0396 and 0409."""
    # A free collar on the shaft carries the socket just ahead of the
    # turning boss. The tail has to be straight before it enters the
    # fairlead at maximum forward travel (69 mm).
    swivel = np.array([.234, .460, .049])
    clip = slide("Ferrule", "ConduitClip")
    clip.revolve(swivel, Y, [(-.010, .013), (-.010, .016), (-.009, .017),
                             (.009, .017), (.010, .016), (.010, .013)], 24, True)
    slide("SwitchChrome", "ClipBolt").revolve(swivel, -X, [
        (.016, .003), (.017, .0034), (.018, .0027), (.018, .0013), (.017, .0013)], 12)
    socket = np.array([.272, .454, .037])
    neck = unit(swivel - socket)
    clip.revolve(socket, neck, [(-.002, .0095), (0., .0102), (.003, .009),
                                 (.0225, .0075), (.025, .0075)], 12)
    path = smooth_curve([
        socket, (.267, .445, .022), (.252, .442, .009),
        (.239, .451, -.010), (.235, .464, -.017),
        (.230, .483, -.0174), (.228, .503, -.008),
        (.228, .519, .0035), (.234, .529, .012),
        (.2387, .535, .015), (.2387, .543, .015)
    ], 240)
    distance = np.r_[0., np.cumsum(np.linalg.norm(np.diff(path, axis=0), axis=1))]
    # Turns close up at the panel. Sample the valley, crown and both shoulders
    # of each bead and restore the curved normals across its crown.
    pitch = np.interp(path[:, 1], [.46, .532], [.00422, .00308])
    turns = np.r_[0., np.cumsum(np.diff(distance)/pitch[1:])]
    phase = np.arange(0, turns[-1], .25)
    coil = np.stack([np.interp(phase, turns, col) for col in path.T], axis=1)
    curve = np.vstack([coil, [.2387, .690, .015]])
    radius = np.interp(curve[:, 1], [.462, .489, .510, .535],
                       [.0080, .0070, .0057, .00512])
    wave = np.r_[2*np.pi*phase, 0.]
    depth = np.clip((.536-curve[:, 1])/.008, 0., 1.)
    radius -= .00052 * np.cos(wave) * depth
    mesh = slide("FlexNickel", "ColumnLoom")
    facets = 11
    mesh.sweep(curve, radius, X, facets)
    rings = mesh.points[0].reshape(len(curve), facets, 3)
    radial = unit(rings-curve[:,None,:])
    tangent = unit(np.gradient(curve,axis=0))
    slope = .85 * np.sin(wave) * depth
    mesh.normals[0] = unit(radial-(slope[:,None]*tangent)[:,None,:]).reshape(-1,3)


def yoke(assembly, fixed, side, column_travel, wheel_turn, *, parked_lead=False):
    """Sculpted horns, centre pad and switches on the existing column and roll joints."""
    name = "Pilot" if side == -1 else "Copilot"
    x = -0.229 if side == -1 else 0.234
    center = np.array([x, 0.410, 0.049])
    joints = [
        ("pitch", center, -Y, column_travel, True),
        ("roll", center, Y, wheel_turn, False),
    ]
    group = assembly.group("Cabin/Controls/" + name, "cockpit_control", joints)
    wheel = group("WheelEnamel", "ControlWheel")

    column_y = .607 if side < 0 else .612
    root = np.array([x, column_y, .049])
    # The pilot ferrule is nearly end-on in 0393 and 0420.
    # Its tapered barrel and the rolled mouth are exposed in 0394.
    bearing = [
        (-.002,.0234), (.001,.0234), (.002,.0226), (.003,.0218),
        (.030,.0171), (.034,.0168), (.035,.0162), (.035,.0139),
        (.034,.0135), (-.002,.0135)] if side > 0 else [
        (-.002,.0227), (.001,.0229), (.002,.0227), (.004,.0214),
        (.025,.0178), (.029,.0173), (.030,.0166), (.030,.0147),
        (.029,.0142), (-.002,.0142)]
    fixed("DrawnMetal" if side > 0 else "SocketSteel",
          "ColumnSocket" if side > 0 else "PilotSocket").revolve(
        root, -Y, bearing, 28, True)
    bush = root - (.031 if side > 0 else .023)*Y
    fixed("Spiral", "ColumnBoot").revolve(bush, -Y, [
        (0.,.0138), (.004,.0145), (.005,.0140), (.005,.0128), (0.,.0128)], 20, True)
    # 0396, 0409 and 0411 locate the four fasteners of the passenger
    # flange slightly above and to the right of the moving shaft.
    flange_x, flange_z, dz = (x, .049, .020) if side < 0 else (.23612, .05113, .023)
    for u in (-.0155, .0155):
        for v in (-dz, dz):
            if side > 0 and v < 0:
                px, pz = (.22032, .02727) if u < 0 else (.25074, .02762)
                washer(fixed, px, pz, .0036)
            elif side > 0:
                # Upper screws on the return, visible under the roll in 0416.
                if u < 0:
                    # Align with the lower ear at the socket flange depth.
                    # The steep views alone confound the seat height and X.
                    setback = panel_sheet.setback(.22160, .07395)
                    washer(fixed, .22160, .07395, .0036,
                           y=column_y-setback, boss=.6064+setback-column_y)
                else:
                    washer(fixed, .2502, .07655, .0036)
            elif u < 0 and v < 0:
                washer(fixed, -.2463, .0307, .0036)
            else:
                washer(fixed, flange_x + u, flange_z + v, .0036)
    group("BrownSteel", "Chrome").bar(center, center + .277 * Y, .0125 if side < 0 else .012, 32)
    if side > 0:
        # The polished shaft is visible through the dark oxblood jacket.
        # Bake transmission over steel into the sleeve finish, retaining
        # the uncoated return and the clearance inside the .0128 bore.
        group("BootResin", "ColumnJacket").revolve(center, Y, [
            (.017, .012), (.017, .0124), (.018, .01252),
            (.254, .01252), (.255, .0124), (.255, .012)], 32, True)
    slide = assembly.group("Cabin/Controls/" + name, "cockpit_control", joints[:1])
    outlet = np.array([-.231, .605, .015]) if side < 0 else np.array([.2387, .611, .015])
    fixed("Spiral", "Grommet").revolve(outlet,-Y, [
        (-.009,.0094), (.002,.0094), (.003,.00875), (.003,.0078), (-.009,.0078)], 16, True)
    if side < 0:
        flight_lead(assembly, slide, joints[0], wheel_turn,
                    gathered=parked_lead)
    else:
        passenger_lead(slide)
    wheel_pad(group, wheel, center, side)
    wheel_switches(assembly, group, wheel, center, side, joints)


def wheel_pad(group, wheel, center, side):
    """Leather front pad, cast neck and underside jack wells."""
    # Six flats with short radiused transitions, a broad waist and a
    # smaller lower landing. The pad rolls over the front of the casting.
    vertices = np.array([(22, 69), (-22, 69), (-34, -20),
                         (-19, -46), (19, -46), (34, -20)]) * .001
    rim = []
    for a, b, c in zip(np.roll(vertices, 1, 0), vertices, np.roll(vertices, -1, 0)):
        for t in np.linspace(0, 1, 5):
            rim.append(b + .212 * ((a - b) * (1 - t)**2 + (c - b) * t**2))
    u, v = np.array(rim).T
    # The bottom of the leather face projects farther aft than the crown.
    shield = np.outer(u, X) + np.outer(v, Z) + np.outer(.152 * (v - .064), Y)
    # The moulded face leans slightly left at the crown (0393, 0420).
    height = (v + .046) / .115
    shield += np.outer(.00068 - .00268 * height, X)
    shield += np.outer(-.00319 + .00273 * height, Y)
    shield += np.outer(.0008 - .00052 * height, Z)
    hub = center.copy()
    if side > 0:
        # 0393 and 0411 expose the cast neck between the column and
        # the copilot pad. Its front seam is set back from the horns.
        hub += .0108 * X + .016 * Y - .0046 * Z
        shield[:, 0] += .03156 * shield[:, 2]
        shield[:, 0] *= 1.055
        # Rake of the upper seam from the 0393 and 0411 crowns.
        shoulder = np.maximum(height - .34, 0.) / .66
        shield -= np.outer(shoulder, (.0045, .00235, .00315))
        shield[:, 2] *= .977
        shield += np.outer(1.-height, -.0027 * X)
        shield += np.outer(height, .0073 * Z)
        wheel.revolve(center + .012 * Y, Y, [(0, .018), (.014, .019), (.022, .015)], 24)
    else:
        shield += np.outer(height, .002 * Z)
        shield[:, 0] -= .0036 + .0034*np.clip(-u/.023, 0., 1.)
    shield = hub_sections(wheel, hub, shield, side)
    group("HubLeather").loft(shield)
    pad_pressing(group, hub + (.00044 if side < 0 else .00347)*Y)
    if side > 0:
        # Extend the lower casting around both counterbores. The front
        # edge rolls back to the thin cap under the leather pad.
        loops = []
        for px, py, low, length in ((.221, .387, .002, .036), (.234, .387, -.004, .046),
                                    (.253, .391, -.0057, .056), (.272, .392, -.0054, .053),
                                    (.294, .393, -.005, .042), (.324, .393, -.005, .034)):
            u, v = rounded(length, .016, .006, 5).T
            loops.append([px, py, low + .008] + np.outer(u, Y) + np.outer(v, Z))
        wheel.loft(loops)
        # The two wells on the underside turn and travel with the wheel.
        # Dimensions from the ellipses in the upward view (0409).
        for px, py, r in ((.2537, .3873, .0104), (.3127, .3879, .005)):
            p = np.array([px, py, -.006])
            wheel.revolve(p, -Z, [(-.016, r + .004), (-.002, r + .0035),
                                    (0., r + .001), (0., r), (-.004, r * .92)], 32, True)
            group("Chrome", "JackRims").revolve(p, -Z, [(-.003, r * .97), (-.00025, r),
                                             (-.00024, r * .96), (-.003, r * .84)], 32, True)
            wheel.bar(p + .004 * Z, p + .0028 * Z, r * .95, 32)


def wheel_switches(assembly, group, wheel, center, side, joints):
    """Seat the switches and guards on the sloping cap planes."""
    frames = casting(wheel, center, side)
    for hand in (-1, 1):
        cap, across, normal, tangent = frames[hand]
        if hand == -1 and side == -1:
            # Split trim paddles sit above a separate glossy switch housing.
            group("WheelEnamel", "RockerBase").box(cap, (.031, .005, .035), .005, 4,
                                                     (across, -normal, tangent), .001)
            for sign in (-1, 1):
                rocker = cap + .0065 * sign * across + .004 * normal
                group("HardRubber").box(rocker, (.012, .008, .026), .002, 3,
                                        (across, -normal, tangent), .001)
                for shift in (-.009, .009):
                    q = rocker + shift * tangent + .004 * normal
                    group("Charcoal").box(q, (.011, .003, .005), .001, 3, (across, -normal, tangent))
            # A steel tab carrying the red disconnect next to the centre pad.
            tab = center - .052 * X - .023 * Y + .0038 * Z
            outline = [(-18,-25),(10,-16),(14,21),(13,23),(-7,22),(-10,20)]
            group("Yellow", "Bracket").loft([
                [tab + .001*(u*X+y*Y+v*Z) for u,v in outline] for y in (1.5,-1.5)])
            button = tab + .013 * Z + .0032 * X
            group("Chrome", "DisconnectCollar").bar(button, button - .006 * Y, .007, 24)
            group("Red").bar(button - .006 * Y, button - .010 * Y, .0058, 24)
            label = "Cabin/Controls/Pilot/DisconnectLabel"
            assembly.display(label, tab + .001 * X - .002 * Y - .002 * Z, .017, .012, "A/P\nDISC")
            assembly.metadata[label] = "HardRubber", "display_surface", joints, "A/P\nDISC"
        else:
            size = (.02214, .002, .03407) if hand < 0 else (.0248, .002, .0334)
            if hand > 0 and side > 0:
                size = (.02285, .002, .03399)
                transmit_switch(group, wheel, cap, across, tangent, normal)
            group("SwitchHead", "CapPlates").box(cap + .0009 * normal, size,
                                           .004, 4, (across, -normal, tangent), .0006)


def hub_sections(wheel, hub, shield, side):
    """Rolled cover over a separate, lower casting. Sections run from shaft to pilot."""
    casting = ((.019, .42), (.003, .62), (-.020, .86), (-.029, .91)) if side > 0 else (
        (.031, .55), (.015, .89), (-.021, .99), (-.034, .997))
    back = np.array([hub + y*Y + r*shield for y, r in casting])
    if side < 0:
        # 0420 exposes the left wall from behind the disconnect. 0393 sees
        # the opposite shoulder, with its crown below the rolled hide.
        back[:, :, 2] -= .01076*np.clip((back[:, :, 2]-hub[2])/.058, 0, 1)
        # The flared neck carries the switch plate at its left shoulder.
        root = np.clip((hub[0]-back[:, :, 0])/.022, 0., 1.)
        waist = np.clip(1.-np.abs(back[:, :, 2]-hub[2])/.051, 0., 1.)
        back[:, :, 0] += .002 - .008*root*waist
        shield[:, 0] += .0045
    wheel.loft(back)
    travel = (0., .25, .66, .80, .91, .95, 1., 1.)
    depth = .00347 if side > 0 else .00044
    scales = (.935, .995, 1., .982, .96, .92, .89, .84)
    start = .028 if side > 0 else .019
    stations = (start, .032, .047, .052, .055, .057, .058, .0583)
    rings = []
    for i, (y, r, t) in enumerate(zip(stations, scales, travel)):
        loop = hub + r*shield
        x, _, z = (loop - (hub if side < 0 else hub-.0046*Z+.0108*X)).T
        if side < 0:
            loop[:, 0] += .00019 + .000574*x/.034
            loop[:, 0] -= .00281*(1-i/7)*np.clip(-x/.020, 0, 1)
            loop[:, 2] += (.00102 - .0045*max(0., (i-3)/4))*np.clip((z+.046)/.115, 0, 1)
        else:
            loop[:, 0] -= .00124*np.clip((x-.010)/.034, 0, 1)
            loop[:, 2] -= .00142*np.clip((z-.003)/.060, 0, 1) + .00023*np.clip(-z/.048, 0, 1)
        rings.append(loop - (y-t*depth)*Y)
    return rings


def pad_pressing(group, hub):
    """Plain 18 by 13 mm bevel pressed into the lower pad."""
    up = unit(Z + .176 * Y)
    aft = np.cross(X, up)
    origin = hub - .0709 * Y - .0125 * Z
    loops = []
    for depth, inset in ((-.004, 0.), (.0001, 0.), (.001, .00072)):
        u, v = rounded(.018 - 2*inset, .013 - 2*inset, .0026 - inset, 4).T
        loops.append(origin + depth * aft + np.outer(u, X) + np.outer(v, up))
    group("HubLeather", "Pressing").loft(loops)


def transmit_switch(group, wheel, cap, across, tangent, normal):
    """The copilot switch sits on the turned-over end of the cap (0397)."""
    along = unit(np.array([-.0858, .9785, -.1876]))
    top = unit(np.cross(across, along))
    end = cap + .0019 * normal + .01699 * tangent
    # Round finger rest below the switch. Fit its silhouette separately
    # from the two flat facets, which would otherwise leave a sharp step.
    rest = cap + np.array([-.00307, .01425, -.01831])
    lat = np.linspace(-1.50, 1.50, 18)
    wheel.revolve(rest, Y, [(.02362 * np.sin(a), .02171 * np.cos(a)) for a in lat], 28)
    head = end + .0093 * along
    wheel.box(head - .010 * top, (.025, .023, .020),
              .002, 3, (across, along, top), .001)
    plate = group("SwitchHead", "CapPlates")
    plate.box(head - .0006 * top, (.02285, .0186, .0016),
              .0014, 3, (across, along, top), .0004)
    steel = group("BluedSteel", "TransmitTrim")
    button = head + .0105 * along - .0054 * top + .002 * across
    steel.bar(button, button + .003 * along, .0052, 20)
    wheel.bar(button, button + .0082 * along, .0022, 16)
    steel.bar(head - .006 * across, head - .006 * across + .0006 * top, .0016, 14)
    # The short MIC stencil follows the shelf, facing the right seat.
    ink = head + .007 * along + .00032 * top
    for path in (((-4, -1.4), (-4, 1.4), (-2.6, -.6), (-1.2, 1.4), (-1.2, -1.4)),
                 ((0, -1.4), (0, 1.4)),
                 ((3.8, 1.), (3.2, 1.4), (2, 1.4), (1.25, .7),
                  (1.25, -.7), (2, -1.4), (3.2, -1.4), (3.8, -1))):
        points = [ink + .001 * (a * across + b * along) for a, b in path]
        for a, b in zip(points, points[1:]):
            steel.bar(a, b, .00022, 5)


def inner_grip(station, origin, tangent, across):
    """Inboard return of the right wheel, from the side profiles in 0411–13."""
    # Corrections in mm relative to the common bar. The palm turns forward
    # behind the switch plate. Leave the plate and hub seating faces fixed.
    dx, dy, dz = (
        (0, 0, 0), (0, 0, 0), (5.74, -3.92, 0), (5.74, -7.83, 0),
        (5.74, -7.83, 0), (5.74, -7.83, 0), (5.74, -7.83, 0),
        (6.81, -7.83, 0), (7.88, -7.83, 0), (8.92, -3.7, 0),
        (9.96, .43, .44), (9.61, 4.56, .88), (9.26, 12.35, 1.33),
        (4.74, 20.15, 1.7), (.4, 16.45, 1.71), (-.3, 8.22, -.22),
        (0, 0, 0),
    )[station]
    tilt = np.radians({11: 1.71, 12: -4.4, 13: -11.95}.get(station, 0))
    c, s = np.cos(tilt), np.sin(tilt)
    turn = np.array(((1, 0, 0), (0, c, -s), (0, s, c)))
    return origin + .001 * np.array((dx, dy, dz)), turn @ tangent, turn @ across


def grip_sections(side):
    """Return the section dimensions for one casting, in mm and degrees."""
    # Station from the hub in mm, bend, cap rake, depth and width.
    # The grip and lower casting are distinct on the two wheels.
    pilot = (
        (23,-26,-20,0,0,45,62), (39,-24,-26,0,0,44,48),
        (75,-20,-33,0,0,41,35), (121,-17,-37,0,0,36,28),
        (130,-17,-35,30,0,35,26), (136,-17,-29,60,0,34,24),
        (138,-17,-20,98,0,33,22), (135,-16,-9,105,0,32,22),
        (127,-14,14,108,0,33,24), (119,-12,36,110,0,34,26),
        (114, -11, 43, 110, 0, 36, 27), (111, -10, 47, 108, 3, 37, 31),
        (108, -11, 51, 105, 8, 39, 44), (107, -12, 57, 99, 20, 41, 45),
        (106, -13, 65, 95, 32, 42, 37), (106, -14, 76, 92, 40, 42, 36),
        (106, -14, 80, 90, 41, 38, 31),
    )
    passenger = (
        (23,-15,-22,0,0,43,55), (42,-16,-27,0,0,40,36),
        (94, -17, -32, 0, 0, 37, 19), (112, -17, -31, 10, 0, 36, 19),
        (120, -17, -28, 32, 0, 35, 20), (126, -17, -22, 60, 0, 34, 21),
        (128, -17, -14, 85, 0, 33, 22), (128, -16, -4, 95, 0, 33, 22),
        (124, -14, 17, 102, 0, 34, 24), (118, -12, 37, 104, 0, 36, 26),
        (115, -11, 47, 104, 0, 37, 27), (113, -12, 52, 103, 3, 38, 32),
        (110, -14, 58, 98, 10, 41, 42), (108, -16, 64, 94, 22, 43, 44),
        (107, -16, 72, 90, 35, 43, 38), (107, -16, 78, 90, 39, 42, 36),
        (107, -16, 80, 90, 39, 39, 33),
    )
    return pilot if side < 0 else passenger


def grip_section(center, hand, side, station, dimensions):
    """Orient one cross-section of the casting and return the frame of its cap."""
    x, y, z, bend, slope, depth, width = dimensions
    if side < 0 and hand > 0:
        # Inner return, constrained by the cropped 0395 heel and both
        # sides of the horn in 0393 and 0420. The inside bend opens out
        # below the palm and the tube straightens under the switch head.
        if station < 10:
            x, y, z, bend = (
                (23,-26,-20,0), (39,-24,-26,0), (75,-20,-33,0),
                (130,-16,-37,0), (139,-15,-35,30), (146,-14,-29,60),
                (148,-14,-20,99), (144,-14,-9,109), (132,-13,13,114),
                (119,-12,36,112),
            )[station]
    b, a = np.radians([bend, slope])
    if hand < 0:
        x -= 11 * np.clip((z - 10) / 60, 0, 1)
    # The bevel under the switch narrows towards each cap (0393, 0420).
    turn = 0.
    if z > 47:
        turn = (z - 47) / 33
        x -= 3.8 * turn
        y += 3.0 * turn
        z += 2.7 * turn
    cap = center + .001 * np.array([hand * x, y, z])
    if side > 0:
        cap += turn * ((.006*X + .001*Y) if hand < 0 else (-.003*X + .008*Z))
    tangent = Y * np.cos(a) + Z * np.sin(a)
    across = hand * Z * np.cos(b) - X * np.sin(b)
    if side < 0 and station < 10:
        # The heel sits below the pad. A deep web dies away into each
        # upright between the palm and the inside radius of the elbow.
        drop = (13, 12, 10, 6, 5, 5, 4, 3, 2, 0)[station]
        cap -= (.001*drop if hand > 0 else .00128*drop)*Z
        if hand > 0:
            cap += .001*(0, 0, 2, 5, 5, 5, 5, 4, 2, 0)[station]*X
        if hand > 0:
            # The casting thickens toward the hub and drops at
            # the lower fillet without lowering the outer elbow.
            cap -= .001*(3., 3., 1.8, .6, 0., 0., 0., 0., 0., 0.)[station]*Z
            width -= (2, 1, 1, 1, 0, 0, 0, 0, 0, 0)[station]
        else:
            width += (7, 5, 3, 1, 0, 0, 0, 0, 0, 0)[station]
    if side < 0 and turn > 0:
        # The thumb rest cants inward on each side, exposing the
        # shoulder of the horn below the switch housing.
        angle = -hand * turn * np.radians(19)
        tangent = unit(tangent + np.tan(angle) * across)
        across = unit(across - (across @ tangent) * tangent)
    if side > 0 and hand < 0 and turn > 0:
        # The top and outboard corners in 0411–13 give two local
        # directions on the plate. Blend them into the moulded grip.
        plane = np.array([.936512, -.089905, -.338914])
        along = np.array([.280881, .770927, .571644])
        tangent = unit((1 - turn) * tangent + turn * along)
        across = (1 - turn) * across - turn * plane
        across = unit(across - np.dot(across, tangent) * tangent)
        cap += turn * np.array([-.000218, .000581, -.003508])
        width -= 9.5 * np.sin(1.8 * turn)
        depth -= 4.5 * np.sin(1.9 * turn)
    if side > 0 and hand < 0:
        # Opposite elbow is seen from behind the bar in 0395.
        dip = np.interp(station, [0, 1, 3, 5, 7, 9], [0., 2., 2., 4., 3., 0.])
        cap += .001 * dip * (-Z - .28 * X + .3 * Y)
        cap, tangent, across = inner_grip(station, cap, tangent, across)
        cap += turn * (.0031 * Z + .0025 * X)
    if side > 0 and hand > 0 and turn > 0:
        # Crossfall of the blank cap and the switch rail behind it.
        tangent = unit((1 - turn) * tangent + turn * np.array([-.3359, .7742, .5364]))
        across = (1 - turn) * across - turn * np.array([.9207, .1498, .3603])
        across = unit(across - np.dot(across, tangent) * tangent)
        cap += turn * np.array([.0012, .003, -.0012])
        depth -= 3. * turn
        width -= 5. * turn
    if side > 0 and hand > 0 and station < 10:
        # Cross sections measured from the outer and inner silhouettes
        # in 0393 and 0398. Keep both edges fair through the elbow.
        x, y, z, width = (
            (18., -13.3, -32.9, 43.), (43.7, -16.3, -36.7, 42.7),
            (97.4, -17.3, -36.1, 38.7), (115., -17.3, -35.2, 37.),
            (128.5, -17.3, -31.6, 34.), (135.3, -17.3, -24.8, 29.),
            (135.9, -17.2, -14.6, 25.), (134., -16.2, -4.8, 24.8),
            (125.4, -14.1, 16.6, 27.2), (118.4, -12., 37., 28.),
        )[station]
        cap = center + .001 * np.array([x, y, z])
    # Round off the underside beneath the copilot grip. In 0409
    # this fillet joins the recessed plate to the leather hub.
    if side > 0 and hand > 0:
        width -= np.interp(station, [0, 1, 2, 4, 6], [10., 8., 3., 1., 0.])
    u, v = rounded(.001 * depth, .001 * width, .005 if station < 8 else .0078, 6).T
    ring = cap + np.outer(u, tangent) + np.outer(v, across)
    if side > 0 and hand < 0:
        # Looking down along the copilot column (0411), the inside
        # web sweeps aft under the pad before meeting the square heel.
        if station < 10:
            x, y, z, width = (
                (23,-27,-41,47), (49,-31,-48,42), (95,-21,-46,31),
                (118,-19,-42,27), (127,-19,-39,26), (132,-20,-32,24),
                (133,-22,-20,23), (128,-24,-7,23), (119,-22,14,24),
                (105,-16,36,26),
            )[station]
            cap = center + .001*np.array([-x,y,z])
            u, v = rounded(.001*depth, .001*width, .005, 6).T
            ring = cap + np.outer(u, tangent) + np.outer(v, across)
    return ring, cap, across, tangent


def casting(wheel, center, side):
    """One casting from switch to switch, with the long flats easing into the boss."""
    frames, halves = {}, {}
    for hand in (-1, 1):
        loops = []
        for i, dimensions in enumerate(grip_sections(side)):
            ring, cap, across, tangent = grip_section(center, hand, side, i, dimensions)
            loops.append(ring)
        halves[hand] = np.array(loops)
        frames[hand] = cap, -across, np.cross(-across, tangent), tangent
        if side < 0:
            rest = center + .001 * np.array([hand * (93 if hand > 0 else 87), -11, 50])
            latitude = np.linspace(-1.48, 1.48, 13)
            profile = zip(.001 + .019 * np.sin(latitude), .020 * np.cos(latitude))
            wheel.revolve(rest, Y, list(profile), 32)
    # The section frame reverses across the shaft. Pair the upper
    # shoulders and the lower heels before rounding the stations.
    halves[-1] = halves[-1][::-1, ::-1]
    bridge = []
    if side > 0:
        u,v = rounded(.042,.051,.005,6).T
        bridge.append(center - .020*Y - .031*Z + np.outer(u,Y) + np.outer(v,Z))
    rings = np.stack([*halves[-1], *bridge, *halves[1]])
    near = .75 * rings[:-1] + .25 * rings[1:]
    far = .25 * rings[:-1] + .75 * rings[1:]
    sweep = np.stack((near, far), axis=1).reshape(-1, *rings.shape[1:])
    wheel.loft(np.concatenate((rings[:1], sweep, rings[-1:])))
    return frames


def trim_scale(assembly, fixed, fascia, trim_pointer_m):
    """The indicator and ribbed wheel sit to the left of the microphone."""
    fixed("HardRubber").box((-.062, .565, -.236), (.009, .006, .068), .004, 3)
    for i in range(-5, 6):
        fixed("Selector").box((-.064, .561, -.236 + i * .0056), (.004, .001, .0012))
    # The two legends straddle the bend in the left cheek of the plinth.
    for name, text, centre, slope in (
        ("Up", "NOSE\nUP", (-.0613, .570, -.3218), -.126),
        ("Down", "NOSE\nDOWN", (-.06384, .5906, -.16861), .118),
    ):
        path = fascia + "/Placards/Trim" + name
        assembly.display(path, centre, .017, .010, text)
        plate = assembly.meshes[path]
        if name == "Down":
            plate.points[0][:, 2] -= .025 * (plate.points[0][:, 0] - centre[0])
        plate.points[0][:, 1] += slope * (plate.points[0][:, 2] - centre[2])
        plate.normals[0][:] = unit(-Y + slope * Z)
    assembly.display(fascia + "/Placards/Takeoff", (-.073, .565, -.236), .006, .030, "T\nA\nK\nE\nO\nF\nF")
    # The 172S adds positive pitch trim to positive trailing-edge-down elevator.
    pointer = assembly.group(
        "Cabin/Controls/TrimPointer",
        "cockpit_control",
        [("trim_elevator", (0, 0, 0), -Z, trim_pointer_m, True)],
    )
    pointer("Selector").box((-.062, .557, -.236), (.012, .012, .004), 0.0024, 3, bevel=0.001)


def power_controls(assembly, fixed, fascia, power_travel, flap_step):
    """Throttle, vernier mixture, and slotted flap selector in lower panel axes."""
    for x, channel, finish in ((0.00215, "throttle_left", "Yoke"), (0.062, "mixture_left", "Red")):
        height = -.06830 if finish == "Yoke" else -.06794
        center = np.array([x, .493, height])
        group = assembly.group(
            "Cabin/Controls/" + channel,
            "cockpit_control",
            [(channel, center, Y, power_travel, True)],
        )
        # The origins and the whole 62 mm slide are shared with the old
        # mechanism. Leave some bright shaft between grip and barrel at full in.
        mount = np.array([x, .596, height])
        nut = fixed("TurnedCollar" if finish == "Yoke" else "BrightCollar", "Collars")
        # Separate flats and rolled shoulders of the hex. Averaging
        # across adjacent flats gave the nut a circular highlight.
        phase = np.arange(7) * np.pi / 3 + (0. if finish == "Yoke" else .31)
        hexagon = np.outer(np.cos(phase), X) + np.outer(np.sin(phase), Z)
        hexagon[-1] = hexagon[0]
        # The mixture packing has a smaller hex and the bore is slightly
        # off centre between the flats. Keep the shaft and travel coaxial.
        if finish != "Yoke":
            hexagon = .911*hexagon - .062*X
        for j in range(6):
            rim = np.array([mount - y*Y + r*hexagon[j:j+2] for y,r in
                            [(0,.016),(.001,.0167),(.0055,.0167),(.007,.015),(.007,.0115),(0,.0115)]])
            nut.add(rim, [(0,1,2),(1,3,2),(2,3,4),(3,5,4),
                          (4,5,6),(5,7,6),(6,7,8),(7,9,8),
                          (8,9,10),(9,11,10),(10,11,0),(11,1,0)])
        barrel = fixed("TurnedNickel" if finish == "Yoke" else "BrightCollar", "Barrel")
        if finish == "Yoke":
            # 0407 shows one narrow band of teeth behind a smooth end
            # rim. Keep the shaft bore open through the rolled edge.
            sleeve = fixed("CastSleeve", "ThrottleSleeve")
            sleeve.revolve(mount, -Y, [(.006,.0132),(.0075,.0132),(.008,.0124),
                                        (.045,.0124),(.049,.0135),(.0505,.0136)], 32)
            knurl_grip(fixed("SatinNickel", "Knurls"), mount - .050 * Y, -Y,
                       .0141, .00194, teeth=44, rows=1, depth=.00015)
            face = fixed("BrightSteel", "FrictionFace")
            face.revolve(mount, -Y, [
                (.0519,.01412),(.05225,.0141),(.05255,.01393),(.05263,.01362),
                (.05263,.00436),(.05246,.00369),(.0519,.00369)
            ], 32, True)
            grip = center - .0548 * Y
        else:
            barrel.revolve(mount, -Y, [
                (.006,.0117),(.014,.01155),(.016,.0110),(.019,.0096),
                (.022,.007),(.0245,.007),(.0255,.0065),(.0256,.00355),(.006,.00355)
            ], 28, True)
            grip = center - .0702 * Y
        radius = .00312 if finish == "Yoke" else .00313
        if finish != "Yoke":
            barrel.revolve(mount, -Y, [(.0254, .0051), (.0259, .0047),
                                       (.0261, .0043), (.0259, .0032)], 32, True)
        group("WhiteChrome", "Chrome").bar(grip, mount, radius, 32)
        # Burnished tracks cut lengthwise by the packing. Keep the marks
        # on the sliding shafts so they disappear into the bush at full in.
        for a, start, length in ((.45, .029, .019), (2.4, .033, .013), (3.5, .028, .011)):
            q = grip + start * Y + radius * (np.sin(a) * X + np.cos(a) * Z)
            group("SatinNickel", "Tracks").bar(q, q + length * Y, .000049, 5)
        if finish == "Yoke":
            group("Alloy", finish).revolve(grip, Y, [
                (-.025, .0129), (-.024, .0146), (-.021, .0164), (-.017, .0174),
                (-.011, .0172), (-.006, .0157), (-.002, .012), (.002, .009), (.014, .0087)
            ], 44)
        else:
            # Six broad scallops, continuous around the shoulder. The
            # push button projects through the inset land in the centre.
            a = np.arange(60) * np.pi / 30
            lobe = np.clip((np.cos(6*a) - .31)/.69, 0., 1.)
            radial = np.outer(np.cos(a), X) - np.outer(np.sin(a), Z)
            sections = [(-25, 12.5, 0), (-24.7, 14.4, 0), (-23.5, 15.6, .65),
                        (-22, 16, 2.2), (-20, 16, 2.7), (-7, 16, 2.7),
                        (-5, 15.9, 2.2), (-3, 15, .6), (0, 12, 0), (9, 10, 0),
                        (24, 10, 0), (26, 9, 0)]
            group(finish).loft([grip + .001*(y*Y + (r+d*lobe[:, None])*radial)
                                for y, r, d in sections])
            group("Alloy", "Nylon").revolve(
                grip - .025 * Y, -Y, [(0, .0113), (.004, .011), (.005, .0096)], 28)

    flap_gate(assembly, fixed, fascia, flap_step)


def flap_gate(assembly, fixed, fascia, step):
    """0395, 0409 and 0412. The gap from UP to 10 is longer than the next two."""
    extra = .0089
    fixed("Scuffed").box((.178, .595, -.07455), (.048, .002, .0631), .003, 4)
    fixed("AnodizedBlack").box((.178, .5937, -.07455), (.0468, .0008, .0619), .003, 4)
    # Recess, rolled edge and one-piece dogleg speed scale in the slot.
    fixed("Charcoal", "GateLip").box((.1767,.593,-.0745), (.0187,.0007,.044), .0021, 3)
    fixed("HardRubber", "GateSlot").box((.1767,.5924,-.0745), (.0178,.0008,.043), .002, 3)
    fixed("Yellow").box((.1697, .5916, -.081), (.00158, .001, .015), .00039, 3)
    fixed("Ivory").box((.1697, .5916, -.064), (.00158, .001, .015), .00039, 3)
    for i in range(4):
        z = -.05655 - (i * step + extra if i else 0)
        assembly.display(fascia + f"/Placards/Flap{i}", (.1646, .593, z), .0072, .0044, f"{10 * i}°")
        fixed("Ivory").box((.161, .592, z), (.00075, .001, .00042))
    for text, z in (("WING", -.0635), ("FLAPS", -.0895)):
        assembly.display(fascia + "/Placards/" + text, (.1593, .593, z), .0036, .019, "\n".join(text))
    scale = []
    for z, right in ((-95.5, 182), (-93, 181), (-80, 178.8), (-76, 178),
                     (-74, 177), (-72, 176), (-55, 176)):
        scale.append(.001*np.array([(171,589,z), (right,589,z), (right,591,z), (171,591,z)]))
    fixed("Ivory", "GateScale").loft(scale)
    fixed("ScaleBlue").box((.1735, .589, -.064), (.005, .0002, .0178))
    # The tiny white 110 is painted on blue. The 85 is printed in black.
    for z in (-.060, -.064):
        fixed("Ivory", "BandNumerals").box((.1735, .5889, z), (.00039, .0002, .0024))
    fixed("Ivory", "BandNumerals").revolve(
        np.array([.1735,.5889,-.068]), -Y, [(0,.001), (.00016,.001),
                                          (.00016,.00067), (0,.00067)], 12, True)
    path = fascia + "/Placards/ArcLower"
    assembly.display(path, (.1748, .58885, -.0816), .0030, .0078, "8\n5")
    assembly.metadata[path] = "Ivory", "display_surface", (), "8\n5"
    for x in (.1596, .1962):
        for z in (-.04962, -.10095):
            retaining_screw(fixed, np.array([x, .5942, z]), -Y, .00348, seated=True,
                            head="Tarnish" if z < -.08 else "Fasteners")
    legend(assembly, "Flaps", "AVOID SLIPS WITH", 176.9, -108.04, 41.3, 4.1, .5936)
    legend(assembly, "FlapsExtended", "FLAPS EXTENDED", 176.9, -112.4, 41.3, 4.1, .5936)
    flap = assembly.group(
        "Cabin/Controls/Flap", "cockpit_control",
        [("flap_selector", (0, 0, 0), -Z, step, True),
         ("flap_selector_off_up", (0, 0, 0), -Z, extra, True)],
    )
    flap("Chrome").bar((.181, .591, -.055), (.181, .556, -.0593), .0019, 16)
    # Shallow wing section. The root dives into the slot and the
    # leading edge sweeps outboard as it rises (0396 and 0409).
    blade = []
    for t, left, right, thick in ((0., .1687, .190, .0088), (.07, .1684, .191, .009),
                                  (.94, .1699, .1972, .0046), (1., .1704, .1969, .0042)):
        u, v = rounded(right - left, thick, .00175, 4).T
        w = .5 + u / (right - left)
        x = (left + right) / 2 + u
        y = .582 - t * (.032 - .006 * w)
        z = -.0567 - .0057 * t + (.001 + .0054 * t) * w + v
        blade.append(np.column_stack([x, y, z]))
    flap("Ivory", "Selector").loft(blade)


def trim_controls(assembly, fixed, fascia, trim_pointer_m, trim_turn):
    """Trim controls and floor pedestal below the switch shelf."""
    # The pedestal is set back at the shelf, then rakes towards the footwell.
    loops = []
    # Below the tray the bevel runs back to the selector, with a small
    # radius on each fold. Its port ends are visible in 0395 and 0406.
    for z, front, width in ((-.582, .570, .158), (-.456, .570, .158),
                            (-.4523, .5719, .158), (-.438, .5808, .158),
                            (-.4361, .5819, .158), (-.434, .582, .158),
                            (-.390, .579, .157), (-.302, .5679, .157),
                            (-.236, .574, .157),
                            (-.178, .58998, .157), (-.161, .592, .157),
                            (-.149, .5926, .157), (-.146, .594, .156),
                            (-.1446, .596, .155), (-.144, .598, .154)):
        u, v = rounded(width, .708 - front, .006, 5).T
        # The pilot side of the lower fold ends near X -72 in 0406.
        # Carry the rounded edge into the full-width wall above the tray.
        inset = np.interp(z, [-.49, -.452, -.436, -.390], [0., .0029, .0029, 0.])
        # 0406 exposes the whole port wall beyond the selector. The
        # sheet flares towards the floor while the tray stays centred.
        flare = np.interp(z, [-.56, -.46, -.35, -.26, -.17], [.011, .010, .009, .006, 0.])
        x = u + .004 + (inset-flare)*np.clip(-u / .068, 0., 1.)
        loops.append(np.column_stack([x, (.708 + front) / 2 + v, np.full_like(u, z)]))
    fixed("Crackle", "Pedestal").loft(loops)
    # Broken rub marks follow the actual rolled corners of the plinth.
    for row, j, start, end in ((6, 12, .08, .30), (6, 12, .46, .52),
                               (7, 12, .1, .46), (7, 17, .4, .72), (9, 17, .4, .75)):
        a, b = loops[row][j], loops[row+1][j]
        fixed("Alloy", "RubMarks").bar(a + start*(b-a), a + end*(b-a), .00038, 5, tip=.00014)
    wheel = np.array([-.0451, .611, -.2352])
    trim = assembly.group(
        "Cabin/Controls/Trim",
        "cockpit_control",
        [("trim_elevator", wheel, X, trim_turn, False)],
    )
    slot = fixed("HardRubber", "TrimSlot")
    slot.box((-.045, .563, -.236), (.020, .004, .154), .009, 4)
    slot.box((-.045, .591, -.165), (.020, .005, .034), .009, 5, bevel=.001)
    trim("Yoke").revolve(wheel, X, [(-.006, .075), (-.006, .079), (-.004, .082),
                                     (.004, .082), (.006, .079), (.006, .075)], 72, True)
    trim("Yoke").bar(wheel - .0045 * X, wheel + .0045 * X, .077, 72)
    # The first exposed scallop centres near (-45,597,-157) mm.
    for a in (np.arange(26) + .15) * (2 * np.pi / 26):
        p = wheel + .082 * (np.cos(a) * Y + np.sin(a) * Z)
        trim("HardRubber").revolve(p, X, [(.0065 * np.sin(t), .0057 * np.cos(t))
                                         for t in np.linspace(-1.40, 1.40, 7)], 10)
    trim_scale(assembly, fixed, fascia, trim_pointer_m)

    pedestal(assembly, fixed, fascia)


def microphone(assembly, fixed, fascia):
    """Clipped handset with a ribbed top and a narrow side visible from aft."""
    # The radiused grille has its flat edge at the talk switch. The
    # two ends of that edge in 0395 and 0407 set the azimuth of the grip.
    top = np.array([.03516, .55916, -.16055])
    up = unit(np.array([-.00091, .18622, .98251]))
    right = unit(np.cross(Y + .0303 * X, up))
    inward = np.cross(up, right)
    basis = (right, inward, up)
    p = top - .057 * up
    bracket = fixed("HardRubber", "Cradle")
    bracket.box(p + .022 * inward - .031 * up, (.036, .030, .032), .004, 3, basis)
    for side in (-1, 1):
        bracket.box(p + side * .012 * right - .032 * up, (.004, .026, .027),
                    .002, 3, basis, bevel=.001)
    # Rake the case back under the grille. The front edge of a level
    # case buried the lowest five slots at the pilot's viewing angle.
    def seat(z, v):
        return np.clip((z-.040)/.017, 0., 1.) * (.515*v + .00135)

    # Thin front face, deep rounded back and narrow heel.
    body = fixed("BlackGloss", "Microphone")
    body.loft([
        p + np.outer(z + seat(z, v), up) + np.outer(u + .0027*np.clip(u/.012, 0, 1)*(z > 0), right) + np.outer(v, inward)
        for z, w, d in ((-.060, .014, .013), (-.057, .016, .018), (-.008, .023, .021),
                        (.027, .029, .024), (.052, .034, .025), (.057, .032, .024))
        for u, v in [rounded(w, d, .004, 4).T]
    ])
    bracket.box(p - .010 * inward - .044 * up, (.022, .003, .005), .002, 3, basis, .0006)
    # Tapered aluminium insert on the handpiece.
    fixed("MicSteel", "MicInlay").loft([
        p + h * up - d * inward + np.outer(x, right) + np.outer(y, inward)
        for h, w, d in ((-.052, .004, .0093), (-.049, .006, .0097), (.001, .014, .0115))
        for x, y in [rounded(w, .0016, .0006, 2).T]])
    body.box(p - .013 * inward + .023 * up, (.015, .007, .025), .002, 3, basis, .001)
    for dz in np.linspace(.014, .032, 8):
        q = p - .0165 * inward + dz * up
        body.bar(q - .006 * right, q + .006 * right, .00053, 6)
    # D-section chrome cap with parallel slots all the way to the lip.
    t = np.linspace(0, np.pi, 17)
    # Triangulated leading corners and apex. The slots follow the
    # tilted cap over the front bevel of the handset, clear of its shell.
    def crown(t):
        return (top - .00074*X - .0032*up + .0007*inward
                + (.0225*t-.0115)*inward + .0115*t*up)

    rim = np.array([crown(np.sin(a)) + .014*np.cos(a)*right for a in t])
    fixed("SatinNickel", "MicCap").loft([rim-.0012*up, rim+.0009*up])
    for t in np.linspace(.04, .95, 13):
        w = .0134 * np.sqrt(1 - t*t)
        q = crown(t) + .001*up
        fixed("HardRubber", "MicSlots").bar(q - w*right, q + w*right, .00039, 6)
    # Handset nameplate on the sloping face beside the trim wheel.
    plate = p + .041 * up - .01265 * inward
    fixed("HardRubber", "MicPlate").box(plate, (.018, .00045, .008), .0008, 2, basis)
    microphone_lead(fixed, top - .115 * up)


def microphone_lead(fixed, anchor):
    """Wind the hanging cable between the heel of the handset and the jack."""
    # 0395 and 0393 locate the return above the shutoff and beside
    # the right edge of the category plate.
    curve = smooth_curve([anchor, (.037, .532, -.319), (.039, .529, -.352),
                          (.044, .525, -.364), (.098, .531, -.400), (.127, .536, -.386),
                          (.127, .538, -.317), (.119, .541, -.237), (.0993, .5764, -.1822),
                          (.0975, .5925, -.176), (.09742, .59715, -.1673)], 520, samples_per_seg=160)
    u = np.linspace(0, 1, len(curve))
    end = np.minimum(u - .217, .816 - u)
    turns = np.cumsum(np.clip(end / .055, 0, 1))
    theta = turns * (2 * np.pi * 53 / turns[-1])
    radius = .004 * (1 + np.cos(np.pi * np.clip(-end / .15, 0, 1)))
    tangent = np.gradient(curve, axis=0)
    side = np.cross(tangent, Y)
    side /= np.linalg.norm(side, axis=1, keepdims=True)
    cable = curve + (radius * np.sin(theta))[:, None] * Y + (radius * np.cos(theta))[:, None] * side
    # Transport the cross section around the helix. A fixed guide flips
    # the mesh each time a turn of the lead becomes parallel to it.
    # Keep every section on the winding, one in four on its smooth tails.
    keep = (end > -.018) | (np.arange(len(u)) % 4 == 0)
    keep[-1] = True
    cable = cable[keep]
    directions = np.gradient(cable, axis=0)
    directions /= np.linalg.norm(directions, axis=1, keepdims=True)
    guide = X
    guides = []
    for axis in directions:
        guide = guide - (guide @ axis) * axis
        guide /= np.linalg.norm(guide)
        guides.append(guide)
    fixed("CoilVinyl", "MicCable").sweep(cable, .00248, guides, 6)
    # The socket mounts in the right wall of the plinth. The front
    # edge of its nut just clears the rolled corner in 0407 and 0409.
    seat = np.array([.08142, .59715, -.16095])
    fixed("Brass", "MicJack").revolve(seat, X, [
        (-.002, .0072), (.0006, .0075), (.001, .0061), (.001, .0047)], 18)
    fixed("SatinNickel", "JackNut").revolve(seat, X, [
        (.0009, .0065), (.0027, .0065), (.0031, .0059)], 6)
    plug = fixed("BlackGloss", "MicPlug")
    plug.revolve(seat, X, [(.0028, .0044), (.004, .0048), (.015, .0047),
                           (.018, .0044), (.019, .0032)], 16)
    plug.revolve(seat + .016*X, -Z, [(-.003, .0037), (.0018, .00436),
                                    (.0042, .0048), (.0062, .0048), (.008, .0032)], 16)
def pedestal(assembly, fixed, fascia):
    """Microphone clip, coiled lead, ashtray, shutoff and selector on the floor plinth."""
    microphone(assembly, fixed, fascia)
    ignition_placard(assembly, fixed, fascia)
    for name, text, x, z, w, h in (
        ("Jack", "MIKE\nJACK", .06213, -.16008, .025, .009),
        # The dense first paragraph is above the two-column utility legend.
        # 0395 gives the outer corners, 0406 the left margin and top rule.
        ("Category", "THE MARKINGS AND PLACARDS INSTALLED IN THIS AIRPLANE CONTAIN OPERATING\n"
         "LIMITATIONS WHICH MUST BE COMPLIED WITH WHEN OPERATING THIS AIRPLANE IN\n"
         "THE NORMAL CATEGORY. OTHER OPERATING LIMITATIONS WHICH MUST BE COMPLIED\n"
         "WITH WHEN OPERATING THIS AIRPLANE IN THIS CATEGORY OR IN THE UTILITY\n"
         "CATEGORY ARE CONTAINED IN THE PILOTS OPERATING HANDBOOK AND FAA\n"
         "APPROVED AIRPLANE FLIGHT MANUAL.\n"
         "NORMAL CATEGORY - NO ACROBATIC MANEUVERS INCLUDING SPINS APPROVED.",
         .023, -.3131, .104, .028),
        ("Utility", "UTILITY CATEGORY - NO ACROBATIC MANEUVERS APPROVED\n"
         "                   EXCEPT THOSE LISTED IN THE PILOTS\n"
         "                   OPERATING HANDBOOK. BAGGAGE AND\n"
         "                   REAR SEAT MUST NOT BE OCCUPIED.\n"
         "SPIN RECOVERY - OPPOSITE RUDDER - FORWARD\n"
         "                   ELEVATOR - NEUTRALIZE CONTROLS.\n"
         "FLIGHT INTO KNOWN ICING CONDITIONS PROHIBITED.\n"
         "THIS AIRPLANE IS CERTIFIED FOR THE FOLLOWING FLIGHT\n"
         "OPERATIONS AS OF DATE OF ORIGINAL AIRWORTHINESS CERTIFICATE\n"
         "DAY - NIGHT - VFR - IFR", .023, -.3538, .104, .048),
        ("Shutoff", "FUEL SHUTOFF\nPULL OFF", .045, -.443, .034, .010),
    ):
        upper = name == "Jack"
        # The lower silk screen slopes towards the trim slot, following
        # the measured change in depth between category and utility lines.
        slope = .14 if upper else -.126
        y = .59111 if upper else .52852 - .126 * z
        if name == "Shutoff":
            # 0395 shows both lines on the bevel below the knob.
            slope = .0089 / .0143
            y = .58045 + slope * (z + .438)
        path = fascia + "/Placards/" + name
        assembly.display(path, (x, y, z), w, h, text)
        for points, normals in zip(assembly.meshes[path].points, assembly.meshes[path].normals, strict=True):
            if upper:
                points[:, 2] -= .032 * (points[:, 0] - x)
            points[:, 1] += slope * (points[:, 2] - z)
            normals[:] = (-Y + slope * Z) / np.hypot(1, slope)
    fixed("Retainer").box((-.021, .579, -.403), (.083, .013, .038), .006, 4, bevel=.003)
    fixed("Charcoal").box((-.021, .572, -.403), (.066, .004, .028), .004)
    fixed("Brushed").bar((-.016, .570, -.417), (.010, .570, -.417), .0016)
    for x in (-.059, .017):
        retaining_screw(fixed, np.array([x, .572, -.403]), -Y, .0032, seated=True)
    fixed("Chrome").bar((.0378, .584, -.4077), (.0378, .553, -.4077), .005)
    fixed("Red").bar((.0378, .559, -.4077), (.0378, .548, -.4077), .0115)
    fixed("Nylon").bar((.0378, .548, -.4077), (.0378, .547, -.4077), .005)
    selector(assembly, fixed, fascia)


def ignition_placard(assembly, fixed, fascia):
    """The label above the handpiece follows the upper slope of the plinth."""
    # The upper rim is almost flush with the pedestal. The folded
    # corner stands proud in 0407. Keep the top edge clear in 0395
    # and the three stack views, where the handpiece hides one end.
    slope, skew, roll = .18, .01, -.014
    def face(x, z, inset=0.):
        x -= 1.72
        z += .25 + roll*x
        return .001 * np.array([x, 589.48 + slope*(z + 160.5) + skew*x - inset, z])

    # The turned corner hides the beginnings of the last two lines in
    # 0395, 0407 and 0411–13. Keep only the lettering visible beyond it.
    lines = (
        (-30.9, "THIS AIRCRAFT IS EQUIPPED WITH AN"),
        (-30.9, "ELECTRONIC IGNITION SYSTEM THAT"),
        (-30.9, "REQUIRES CONTINUOUS ELECTRICAL POWER."),
        (-30.9, "DO NOT OPERATE AIRCRAFT WITH"),
        (-25.9, "W BATTERY VOLTAGE OR AN"),
        (-21.5, "ERATIVE CHARGING SYSTEM."),
    )
    registration = (.22, .75, .77, .32, .26, .29)
    for i, (left, text) in enumerate(lines):
        path = fascia + "/Placards/Ignition" + (str(i) if i else "")
        z = -152.40 - 3.14 * i
        centre = face((38.6 + left) / 2 + registration[i], z, .25)
        assembly.display(path, centre, .001 * (37.8 - left), .003, text)
        mesh = assembly.meshes[path]
        quad = mesh.points[0]
        dx = quad[:, 0] - centre[0]
        quad[:, 2] += roll*dx
        quad[:, 1] += slope*(quad[:, 2] - centre[2]) + skew*dx
        mesh.normals[0][:] = unit(skew*X - Y + slope*Z)

    corners = np.array([face(x, z) for x, z in (
        (-32, -150.5), (-32, -158.6), (-21.3, -170.5), (40.1, -170.5), (40.1, -150.5))])
    fixed("HardRubber").loft([corners + .006 * Y, corners])
    fixed("Ivory").sweep(corners-.00023*Y, .00016, Y, 5, closed=True)
    fold = np.array([face(-33, -158.4, .4), face(-21, -171, .4), face(-21.8, -164.9, 2)])
    fixed("DoorTrim").loft([fold + .0002 * Y, fold])


def selector(assembly, fixed, fascia):
    """The white lever and its plate sit just above the floor in 0395 and 0406."""
    fuel = np.array([-.0037, .5090, -.4602])
    angle = np.radians(8.5)
    along = Y * np.cos(angle) + Z * np.sin(angle)
    normal = np.cross(X, along)
    axes = (X, normal, -along)
    # Vertical foot walls, with a sloped rolled landing around the plate.
    u, v = rounded(.158, .143, .012, 6).T
    rim = fuel + .007 * X + np.outer(u, X) + np.outer(v, along)
    base = rim.copy()
    base[:, 2] = FLOOR - PANEL_FRAME[2] - .001
    fixed("Crackle", "SelectorFoot").loft([base, rim - .005 * Z, fuel + .96 * (rim - fuel)])
    for x, z, length in ((-.051, -.051, .028), (-.021, -.051, .006), (.038, -.051, .016)):
        q = fuel + x * X + .00292 * normal + z * along
        fixed("Alloy", "RubMarks").bar(q, q + length * X, .00039, 6, tip=.00015)
    fixed("AnodizedBlack", "SelectorPlate").box(fuel + .007 * X, (.143, .006, .105), .012, 5, axes, .002)
    lever = fixed("Ivory", "FuelPointer")
    lever.bar(fuel + .003 * normal, fuel + .021 * normal, .011, 32)
    lever.loft([fuel + .015 * normal + d * along + np.outer(a, X) - np.outer(b, normal)
                for d, w, h in ((-.022, .013, .012), (-.020, .014, .015),
                                (-.009, .019, .015), (.008, .018, .014), (.045, .004, .009))
                for a, b in [rounded(w, h, .002, 3).T]])
    fixed("Brushed").revolve(fuel, normal, [(.020, .007), (.022, .007), (.023, .006)])
    fixed("Retainer").bar(fuel + .023 * normal, fuel + .0235 * normal, .004, 18)
    fixed("HardRubber").bar(fuel + .039 * along + .020 * normal,
                            fuel + .043 * along + .020 * normal, .002, 8, tip=.0004)
    track = fixed("Ivory", "SelectorTrack")
    # The lines on the two wings of the diagram converge inboard.
    # Coordinates on the sloped selector plate in 0395, in mm.
    for side, inner, outer in ((-1, 12., 43.7), (1, 8., 40.4)):
        for ends in (((inner, 6.), (outer, 5.)), ((inner, -14.), (outer, -6.5))):
            a, b = [fuel + .0033*normal + .001*(side*x*X + y*along) for x, y in ends]
            axis = unit(b-a)
            track.box((a+b)/2, (np.linalg.norm(b-a)+.002, .0006, .0037),
                      axes=(axis, normal, np.cross(axis, normal)))
        for x, y, length in ((outer, -.75, 13.), (inner, 24., 37.)):
            track.box(fuel + .001*(side*x*X + y*along) + .0033*normal,
                      (.0038, .0006, .001*length), axes=axes)
    track.box(fuel - .002*X + .042*along + .0033*normal, (.022, .0006, .003), axes=axes)
    legends = ((-.0553, 0, "LEFT\n26.5 GAL.\nLEVEL\nFLIGHT\nONLY"), (0, .047, "BOTH"),
               (.050, 0, "RIGHT\n26.5 GAL.\nLEVEL\nFLIGHT\nONLY"),
               (.021, .045, "ALL FLIGHT\nATTITUDES"), (-.024, .045, "TAKEOFF\nLANDING"),
               (.0464, .0294, "FUEL\nSELECTOR"))
    for i, (x, y, text) in enumerate(legends):
        name = fascia + f"/Placards/Fuel{i}"
        assembly.display(name, np.zeros(3), .014 if i < 3 else .019, .023 if y == 0 else .010, text)
        mesh = assembly.meshes[name]
        points = mesh.points[0]
        points[:] = (fuel + .0034 * normal + np.outer(points[:, 0] + x, X)
                     + np.outer(points[:, 2] + y, along))
        mesh.normals[0][:] = normal
    for x, y, spread in ((.0105, -.042, .0595), (-.002, -.0012, .025)):
        for sign in (-1, 1):
            retaining_screw(fixed, fuel + (x + sign * spread) * X + y * along + .003 * normal,
                            normal, .003, seated=True)


def pedals(assembly, pedal_travel):
    """Treads pivot with the two staggered torque tubes under the heel boards."""
    for side, name, shaft, brake_y, pickup_x in (
        (-1, "Left", .92818, 1.083, (-.317, .174)),
        (1, "Right", .96818, 1.035, (-.102, .336)),
    ):
        path = "Cabin/Controls/" + name + "Pedals"
        angle = -side * np.arcsin(pedal_travel / .194)
        tube = to_survey([0, shaft, FLOOR-.038])
        joints = [("yaw", tube, X, angle, False)]
        pedal = assembly.group(path, "cockpit_control", joints)
        for seat, x in enumerate(pickup_x):
            # The torque-tube arm and toe casting have separate axes.
            # Keep the pin and stem seam fixed as the toe plate inclines.
            pin_up = np.cos(np.radians(21))*Z + np.sin(np.radians(21))*Y
            grip = tread_centre(seat, side)
            centre = grip - .02787*pin_up
            axis_x = centre[0]
            pivot = centre + .01565*Y - .00387*Z
            axis = tube + axis_x*X
            # The lower 32 mm of the 13 mm stem belong to the torque tube.
            seam = axis + .032*unit(pivot-axis)
            # The port toe casting steps forward of the lower stem.
            # Retain both the torque-tube seam and the brake pickup.
            knuckle = pivot + .019*Y if not seat and side < 0 else pivot
            pedal("BluedSteel").bar(seam, knuckle, .0065, 12)
            pedal("Oxide").bar(seam + .026*unit(knuckle-seam), knuckle, .0085, 12)
            pedal("Alloy").bar(knuckle - .045*X, knuckle + .045*X, .006, 12)
            # Grip rows 1/4 and 9/12 in 0395 and 0406.
            # The port casting is asymmetric about its arm. Three views
            # locate its pad centre independently of the underfloor pin.
            if not seat:
                grip = np.array([-.32915, .92935, -.21910] if side < 0 else
                                [-.16141, .93114, -.21629])
            rake = np.deg2rad((14.66 if side < 0 else 14.88) if not seat else 20.)
            up = np.cos(rake)*Z + np.sin(rake)*Y
            tread(pedal, grip - .02865*up, up, not seat and side < 0)
            pedal("BluedSteel").bar(knuckle, grip - .02865*up + .014*Y, .007, 10)
            for sign in (-1, 1):
                cheek = knuckle + sign*.034*X
                pedal("BluedSteel").bar(cheek, cheek-.018*up, .007, 8)
                pedal("Alloy").bar(cheek, cheek+sign*.006*X, .0087, 8)
            pickup = to_survey([x, brake_y, FLOOR+.029])
            toe_link(assembly, path, pedal, pivot, knuckle, joints, side, pickup)


def toe_link(assembly, path, pedal, pivot, knuckle, joints, side, pickup):
    """Telescoping rod from a cast lug to the neutral brake bellcrank pin."""
    upper = np.array([pickup[0], pivot[1]+.018, pivot[2]+.032])
    joint_axis = knuckle + (upper[0]-knuckle[0])*X
    pedal("Alloy").bar(joint_axis, joint_axis + .010*Y + .018*Z, .0068, 8)
    pedal("BluedSteel").bar(knuckle + .74*(upper[0]-knuckle[0])*X, upper, .0052)
    pedal("Alloy").bar(upper - .008*X, upper + .008*X, .0045)
    # Approximate the changing link angle by the secant between rudder
    # stops. Bias half the mid-stroke bow into the socket clearance.
    left = side < 0
    _, tube, _, travel, _ = joints[0]
    radius = upper - tube
    angles = []
    for a in (-travel, 0., travel):
        link = tube - pickup + np.cos(a)*radius + np.sin(a)*np.cross(X, radius)
        angles.append(np.arctan2(link[2], link[1]))
    lo, mid, hi = np.unwrap(angles)
    turn = (hi-lo)/2
    neutral = (lo+2*mid+hi)/4
    axis = np.cos(neutral)*Y + np.sin(neutral)*Z
    stem = assembly.group(path, "cockpit_control", joints + [
        ("yaw", upper, X, turn - joints[0][3], False)])
    barrel = assembly.group(path, "cockpit_control", [("yaw", pickup, X, turn, False)])
    joint = "Port" if pickup[0] < 0 else "Starboard"
    stem("Alloy", joint+"Rod").bar(upper, upper - (.128 if left else .106)*axis, .0032)
    end = pickup + (.136 if left else .115)*axis
    link = barrel("BluedSteel", joint+"Link")
    link.bar(pickup, end, .007)
    link.bar(end-.015*axis, end, .0085)
    link.bar(pickup-.005*X, pickup+.005*X, .008)


def tread(pedal, centre, up, port):
    """Flared cast frame with three rows of four raised rubber squares."""
    aft = np.cross(X, up)
    axes = (X, -aft, up)
    # The cast toe piece tilts about its centre grip row. Set its
    # plane from the corner pads in 0393, 0395 and 0420, retaining the
    # separate heel and torque-tube datums below.
    pivot = centre + .02865 * up
    across, rise = X, up
    if centre[0] < 0:
        if port:
            pivot = pivot + np.array([-.00025, .00255, -.00051])
            across = unit(X + .039*Y + .0318*Z)
            rise = unit(up - .024*Y)
        else:
            pivot = pivot + np.array([-.00047, .00066, .00051])
            across = unit(X + .0074*Y + .018*Z)
            rise = unit(up - .0097*Y)
        rise = unit(rise - np.dot(rise, across)*across)
    # Midlines of the three rows in 0406 put the pilot casting 2.1 mm
    # down the face, with a 29.4 mm pitch. Keep the separate heel land.
    spacing = .02865
    if centre[0] < 0:
        pivot = pivot - .0021*rise
        spacing = .03065
    face = np.cross(across, rise)
    plate = pedal("Scuffed", "Charcoal")
    sections = []
    for h, width in [(-77, 105), (-75, 115), (-68, 120), (-12, 120),
                     (54, 98), (61, 98), (67, 92), (70, 80)]:
        u, v = rounded(width, 15, 3, 3).T
        if centre[0] < 0:
            h += np.interp(h, [-77,-12,54,70], [-6,0,3,4.5])
        sections.append(pivot + .001*((h-28.65)*rise + np.outer(u, across) - np.outer(v+10, face)))
    plate.loft(sections)
    for row, pitch in enumerate((.02965, .0269, .02448)):
        for col in (-1.5, -.5, .5, 1.5):
            p = pivot + col*pitch*across + (row-1)*spacing*rise
            frame = (across, -face, rise)
            pedal("Retainer", "WornEdges").box(p-.002*face, (pitch-.002, .004, .026),
                                                .0035, 2, frame, .001, seated=True)
            pedal("Scuffed", "Pads").box(p, (pitch-.005, .003, .023), .003, 2, frame, .001, seated=True)
    # Heel lands, including return depth, measured separately from
    # the grip plane at both visible corners of the pilot's right tread.
    heel = centre - (.05374 if port else .05865)*up + (.02681 if port else .01584)*aft
    if centre[0] < 0 and not port:
        # The inboard end of the right heel rolls up about two mm in
        # 0393 and 0420. Keep the left lip on its land in 0395.
        across = unit(X + .02485*Y + .02069*Z)
        heel += np.array([.00080, .00120, -.00008])
        aft = unit(np.cross(across, up))
        up = np.cross(aft, across)
        axes = (across, -aft, up)
    if centre[0] < 0:
        heel -= .007*up
    pedal("Scuffed", "Heel").box(heel, (.120, .037, .034), .007, 4, axes, .004)
    for sign in (-1, 1):
        pedal("Retainer").box(heel + sign*.059*axes[0] - .006*aft, (.003, .037, .034), .001, 2, axes)
    for z in (-.009, 0, .009):
        pedal("Tread", "HeelRibs").box(heel + z*up + .018*aft, (.110, .004, .005),
                                       .0015, 2, axes, .001)

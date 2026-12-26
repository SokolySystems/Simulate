"""Avionics stack, lower switch panel, sculpted yokes, pedestal controls and pedals."""

import numpy as np
from cabin_stations import FLOOR, PANEL_FRAME, to_survey, tread_centre
from switch_panel import legend, washer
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


def flight_lead(assembly, slide, pitch, wheel_turn):
    """Pilot spiral on a sliding feed and a swivel below the column."""
    # The two fairleads have the same XZ. A turn about their common
    # axis swings the whole loop without stretching it or walking either
    # end across the panel. Only the plain shank slides in the gland.
    axis = np.array([-.231, .536, .015])
    joints = [pitch, ("roll", axis, Y, wheel_turn, False)]
    part = assembly.group("Cabin/Controls/Pilot", "cockpit_control", joints)
    # Centre line from the locked shaft views 0394 and 0410. Coordinates
    # are relative to the socket at the forward stop, in millimetres.
    path = axis + .001 * smooth_curve([
        (0,0,0), (-.8,-10.9,-3.1), (-8.2,-32.5,-12.3), (-20.8,-56.4,-22.7),
        (-39.7,-87.2,-30.5), (-58.6,-113.1,-39.5), (-64.5,-126.3,-57.6),
        (-63.9,-131.7,-78.4), (-60.5,-135,-94.7), (-47.5,-139.6,-103.8),
        (-31.9,-144.2,-100.8), (-13.9,-146.1,-86),
        (1,-128,-68), (5,-113,-46), (2,-108,-19), (0,-93,0)
    ], 562)
    # Transport the winding frame through the bend. The open turns
    # expose the back of the same jacket. There is no second white cord.
    tangent = unit(np.gradient(path, axis=0))
    u = np.empty_like(tangent)
    guide = X
    for j, direction in enumerate(tangent):
        guide = unit(guide - np.dot(guide, direction)*direction)
        u[j] = guide
    distance = np.r_[0., np.cumsum(np.linalg.norm(np.diff(path,axis=0),axis=1))]
    theta = 2*np.pi*distance/.0053
    radial = u*np.cos(theta[:,None]) + np.cross(tangent,u)*np.sin(theta[:,None])
    wire = path + .00446*radial
    jacket = part("CoilVinyl", "PilotSpiral")
    jacket.sweep(wire, .00189, radial, 6)
    # Use the tube normals at the vertices, independent of the oblique
    # triangles connecting the sections of the helix.
    jacket.normals[0] = unit(jacket.points[0].reshape(-1,6,3)-wire[:,None]).reshape(-1,3)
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
    path = smooth_curve([
        (.234, .414, .026), (.22935, .41617, .00413), (.23342, .48405, -.01732),
        (.23410, .52207, .00153), (.2387, .54050, .01420),
        (.2387, .54762, .01420), (.2387, .68262, .01420)
    ], 310)
    distance = np.r_[0., np.cumsum(np.linalg.norm(np.diff(path, axis=0),axis=1))]
    end = distance[-1] - .075
    stations = np.r_[np.linspace(0.,end,round(end/.00465)*4+1),distance[-1]]
    curve = np.stack([np.interp(stations, distance, col) for col in path.T], axis=1)
    radius = np.interp(curve[:, 1], [.409, .486, .506, .540], [.0091,.00875,.00795,.00695])
    radius[:-1] += .00083*np.cos(np.arange(len(curve)-1)*np.pi/2)
    mesh = slide("FlexNickel", "ColumnLoom")
    mesh.sweep(curve, radius, X, 11)
    rings = mesh.points[0].reshape(len(curve),11,3)
    radial = unit(rings-curve[:,None,:])
    around = np.cross(unit(np.gradient(curve,axis=0))[:,None,:],radial)
    mesh.normals[0] = unit(np.cross(around,np.gradient(rings,axis=0))).reshape(-1,3)


def yoke(assembly, fixed, side, column_travel, wheel_turn):
    """Sculpted horns, centre pad and switches on the existing column and roll joints."""
    name = "Pilot" if side == -1 else "Copilot"
    x = -0.229 if side == -1 else 0.234
    center = np.array([x, 0.410, 0.049])
    joints = [
        ("pitch", center, -Y, column_travel, True),
        ("roll", center, Y, wheel_turn, False),
    ]
    group = assembly.group("Cabin/Controls/" + name, "cockpit_control", joints)
    wheel = group("BlackGloss", "ControlWheel")

    column_y = .607 if side < 0 else .612
    root = np.array([x, column_y, .049])
    fixed("DrawnMetal", "ColumnSocket").revolve(root, -Y, [
        (-.002,.0234), (.001,.0234), (.002,.0226), (.003,.0218),
        (.030,.0171), (.034,.0168), (.035,.0162), (.035,.0139),
        (.034,.0135), (-.002,.0135)], 24, True)
    fixed("Spiral", "ColumnBoot").revolve(root, -Y, [
        (.031,.0138), (.035,.0145), (.036,.0140), (.036,.0128), (.031,.0128)], 20, True)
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
                px, pz = (.2200, .0761) if u < 0 else (.2488, .0785)
                washer(fixed, px, pz, .0036)
            elif u < 0 and v < 0:
                washer(fixed, -.2463, .0307, .0036)
            else:
                washer(fixed, flange_x + u, flange_z + v, .0036)
    group("BrownSteel", "Chrome").bar(center, center + .277 * Y, .0125, 32)
    slide = assembly.group("Cabin/Controls/" + name, "cockpit_control", joints[:1])
    outlet = np.array([-.231, .605, .015]) if side < 0 else np.array([.2387,.611,.0142])
    fixed("Spiral", "Grommet").revolve(outlet,-Y, [
        (-.009,.0094), (.002,.0094), (.003,.00875), (.003,.0078), (-.009,.0078)], 16, True)
    if side < 0:
        flight_lead(assembly, slide, joints[0], wheel_turn)
    else:
        passenger_lead(slide)

    # Six flats with short radiused transitions, a broad waist and a
    # smaller lower landing. The pad rolls over the front of the casting.
    vertices = np.array([(22, 69), (-22, 69), (-34, -20),
                         (-19, -46), (19, -46), (34, -20)]) * .001
    rim = []
    for a, b, c in zip(np.roll(vertices, 1, 0), vertices, np.roll(vertices, -1, 0)):
        for t in np.linspace(0, 1, 5):
            rim.append(b + .14 * ((a - b) * (1 - t)**2 + (c - b) * t**2))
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
        hub += .0085 * X + .015 * Y - .0083 * Z
        shield[:, 0] += .03156 * shield[:, 2]
        shield[:, 0] *= 1.08
        shield[:, 2] *= .977
        wheel.revolve(center + .012 * Y, Y, [(0, .018), (.030, .019), (.041, .015)], 24)
    wheel.loft([hub + y * Y + r * shield for y, r in
                (((.019, .42), (.003, .62), (-.020, .86), (-.029, .91)) if side > 0 else
                 ((.031, .55), (.015, .97), (-.023, 1.03), (-.029, 1.00)))])
    group("HubLeather").loft([hub + y * Y + r * shield for y, r in
                              ((-.028, .96), (-.031, 1), (-.049, 1), (-.052, .99),
                               (-.055, .96), (-.057, .92), (-.058, .89), (-.0583, .84))])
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
    for hand in (-1, 1):
        cap, across, normal, tangent = horn(wheel, center, hand, side)
        if hand == -1 and side == -1:
            for sign in (-1, 1):
                rocker = cap + .0065 * sign * X + .003 * normal
                group("HardRubber").box(rocker, (.012, .008, .026), .002, 3,
                                        (X, -normal, tangent), .001)
                for shift in (-.009, .009):
                    q = rocker + shift * tangent + .004 * normal
                    group("Charcoal").box(q, (.011, .003, .005), .001, 3, (X, -normal, tangent))
            # A steel tab carrying the red disconnect next to the centre pad.
            tilt = np.radians(11)
            right = np.cos(tilt) * X - np.sin(tilt) * Z
            tab = center - .053 * X - .023 * Y + .0025 * Z
            group("Yellow").box(tab, (.026, .003, .050), .003, 3, (right, Y, np.cross(right, Y)), .001)
            button = tab + .013 * Z + .0032 * X
            group("Chrome", "DisconnectCollar").bar(button, button - .006 * Y, .007)
            group("Red").bar(button - .006 * Y, button - .010 * Y, .0058)
            label = "Cabin/Controls/Pilot/DisconnectLabel"
            assembly.display(label, tab + .001 * X - .002 * Y - .002 * Z, .017, .012, "A/P\nDISC")
            assembly.metadata[label] = "HardRubber", "display_surface", joints, "A/P\nDISC"
        else:
            size = (.02214, .002, .03407) if hand < 0 else (.0248, .002, .0334)
            if hand > 0 and side > 0:
                size = (.02285, .002, .03399)
                transmit_switch(group, wheel, cap, across, tangent, normal)
            group("Yoke", "CapPlates").box(cap + .0009 * normal, size,
                                           .004, 4, (across, -normal, tangent), .0006)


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
    plate = group("Yoke", "CapPlates")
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


def horn(wheel, center, hand, side):
    """Bar to palm swell. Rotate the section into the bend, then slope the cap."""
    loops = []
    # mm from the column, section angle, fore/aft depth and width.
    for x, y, z, bend, slope, depth, width in (
        (18, -13, -27, 0, 0, 44, 24), (42, -16, -31, 0, 0, 40, 21),
        (94, -17, -32, 0, 0, 37, 19), (112, -17, -31, 10, 0, 36, 19),
        (120, -17, -28, 32, 0, 35, 20), (126, -17, -22, 60, 0, 34, 21),
        (128, -17, -14, 85, 0, 33, 22), (128, -16, -4, 95, 0, 33, 22),
        (124, -14, 17, 102, 0, 34, 24), (118, -12, 37, 104, 0, 36, 26),
        (115, -11, 47, 104, 0, 37, 27), (113, -12, 52, 103, 3, 38, 32),
        (110, -14, 58, 98, 10, 41, 42), (108, -16, 64, 94, 22, 43, 44),
        (107, -16, 72, 90, 35, 43, 38), (107, -16, 78, 90, 39, 42, 36),
        (107, -16, 80, 90, 39, 39, 33),
    ):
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
        tangent = Y * np.cos(a) + Z * np.sin(a)
        across = hand * Z * np.cos(b) - X * np.sin(b)
        if side > 0 and hand < 0 and turn > 0:
            # The top and outboard corners in 0411–13 give two local
            # directions on the plate. Blend them into the moulded grip.
            plane = np.array([.936512, -.089905, -.338914])
            along = np.array([.280881, .770927, .571644])
            tangent = unit((1 - turn) * tangent + turn * along)
            across = (1 - turn) * across - turn * plane
            across = unit(across - np.dot(across, tangent) * tangent)
            cap += turn * np.array([-.000218, .000581, -.000808])
            width -= 9.5 * np.sin(1.8 * turn)
            depth -= 4.5 * np.sin(1.9 * turn)
        if side > 0 and hand < 0:
            cap, tangent, across = inner_grip(len(loops), cap, tangent, across)
        if side > 0 and hand > 0 and turn > 0:
            # Crossfall of the blank cap and the switch rail behind it.
            tangent = unit((1 - turn) * tangent + turn * np.array([-.3359, .7742, .5364]))
            across = (1 - turn) * across - turn * np.array([.9207, .1498, .3603])
            across = unit(across - np.dot(across, tangent) * tangent)
            cap += turn * np.array([-.000212, .004272, .004042])
            depth -= 3. * turn
            width -= 5. * turn
        if side > 0 and hand > 0 and len(loops) < 10:
            # Cross sections measured from the outer and inner silhouettes
            # in 0393 and 0398. Keep both edges fair through the elbow.
            x, y, z, width = (
                (18., -13.3, -32.9, 43.), (43.7, -16.3, -36.7, 42.7),
                (97.4, -17.3, -36.1, 38.7), (115., -17.3, -35.2, 37.),
                (128.5, -17.3, -31.6, 34.), (135.3, -17.3, -24.8, 29.),
                (135.9, -17.2, -14.6, 25.), (134., -16.2, -4.8, 24.8),
                (125.4, -14.1, 16.6, 27.2), (118.4, -12., 37., 28.),
            )[len(loops)]
            cap = center + .001 * np.array([x, y, z])
        # Round off the underside beneath the copilot grip. In 0409
        # this fillet joins the recessed plate to the leather hub.
        if side > 0 and hand > 0:
            width -= np.interp(len(loops), [0, 1, 2, 4, 6], [10., 8., 3., 1., 0.])
        u, v = rounded(.001 * depth, .001 * width, .0078, 5).T
        ring = cap + np.outer(u, tangent) + np.outer(v, across)
        if side != hand:
            # Both inner bars dip below the base of the padded hub in
            # 0395. Keep the upright and grip fixed as the section turns.
            reach = hand * (ring[:, 0] - center[0])
            blend = np.clip((reach - .019) / .027, 0., 1.)
            blend *= np.clip((.060 - ring[:, 2]) / .042, 0., 1.)
            depth = np.interp(reach, [.020, .046, .095, .119], [0., .014, .0157, .016])
            ring[:, 0] += hand * .0107 * blend * np.clip((reach - .065) / .036, 0., 1.)
            ring[:, 1] -= .003 * blend
            ring[:, 2] -= depth * blend * np.clip((.037 - ring[:, 2]) / .018, 0., 1.)
        loops.append(ring)
    # Cut the corners along each longitudinal line of the moulding.
    # Convex combinations keep the short inside elbow from doubling
    # back. The cap and the column end keep their measured stations.
    rings = np.asarray(loops)
    near = .75 * rings[:-1] + .25 * rings[1:]
    far = .25 * rings[:-1] + .75 * rings[1:]
    sweep = np.stack((near, far), axis=1).reshape(-1, *rings.shape[1:])
    wheel.loft(np.concatenate((rings[:1], sweep, rings[-1:])))
    return cap, -across, np.cross(-across, tangent), tangent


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
        nut = fixed("DrawnMetal", "Collars")
        nut.revolve(mount, -Y, [(0,.016),(.001,.0167),(.0055,.0167),(.007,.015)], 6)
        barrel = fixed("TurnedNickel", "Barrel")
        if finish == "Yoke":
            # 0407 shows one narrow band of teeth behind a smooth end
            # rim. Keep the shaft bore open through the rolled edge.
            sleeve = fixed("MachinedSteel", "ThrottleSleeve")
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
                (.006,.0125),(.014,.0124),(.016,.0118),(.019,.010),
                (.022,.007),(.0245,.007),(.0255,.0065),(.0256,.00355),(.006,.00355)
            ], 28, True)
            grip = center - .0702 * Y
        radius = .00332 if finish == "Yoke" else .00313
        group("PolishedRod", "Chrome").bar(grip, mount, radius, 32)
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

    flap_gate(assembly, fixed, fascia, flap_step)


def flap_gate(assembly, fixed, fascia, step):
    """0395, 0409 and 0412. The gap from UP to 10 is longer than the next two."""
    extra = .0089
    fixed("Scuffed").box((.178, .595, -.075), (.048, .002, .064), .003, 4)
    fixed("AnodizedBlack").box((.178, .5937, -.075), (.038, .0008, .054), .003, 4)
    fixed("HardRubber").box((.1785, .592, -.071), (.018, .002, .038), .003, 3)
    fixed("Yellow").box((.169, .591, -.080), (.002, .001, .018), .001, 3)
    fixed("Ivory").box((.169, .591, -.063), (.002, .001, .016), .001, 3)
    for i in range(4):
        z = -.0567 - (i * step + extra if i else 0)
        assembly.display(fascia + f"/Placards/Flap{i}", (.1641, .593, z), .0076, .0046, f"{10 * i}°")
        fixed("Ivory").box((.1605, .592, z), (.001, .001, .0005))
        fixed("HardRubber").bar((.187, .593, z), (.187, .591, z), .0025, 14)
    for text, z in (("WING", -.064), ("FLAPS", -.0889)):
        assembly.display(fascia + "/Placards/" + text, (.1586, .593, z), .004, .020, "\n".join(text))
    for name, text, z, color in (("Upper", "1\n1\n0", -.062, "ScaleBlue"),
                                  ("Lower", "8\n5", -.080, "Ivory")):
        path = fascia + "/Placards/Arc" + name
        assembly.display(path, (.1732, .589, z - .0024), .0056, .018, text)
        assembly.metadata[path] = color, "display_surface", (), text
    for x in (.1596, .1962):
        for z in (-.04962, -.10095):
            retaining_screw(fixed, np.array([x, .5942, z]), -Y, .0032)
    legend(assembly, "Flaps", "AVOID SLIPS WITH", 176.05, -108.12, 41.3, 4.62, .5936, horizontal=.165)
    legend(assembly, "FlapsExtended", "FLAPS EXTENDED", 176.05, -112.72, 41.3, 4.62, .5936, horizontal=.149)
    flap = assembly.group(
        "Cabin/Controls/Flap", "cockpit_control",
        [("flap_selector", (0, 0, 0), -Z, step, True),
         ("flap_selector_off_up", (0, 0, 0), -Z, extra, True)],
    )
    flap("Chrome").bar((.181, .591, -.055), (.181, .553, -.060), .0026, 16)
    # Shallow wing section. The root dives into the slot and the
    # leading edge sweeps outboard as it rises (0396 and 0409).
    blade = []
    for t, left, right, thick in ((0., .1687, .190, .0088), (.07, .1684, .191, .009),
                                  (.94, .1699, .1967, .0046), (1., .1704, .1964, .0042)):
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
        # The pilot side of the lower fold ends at X -70.3 in 0406.
        # Carry the rounded edge into the full-width wall above the tray.
        inset = np.interp(z, [-.49, -.452, -.436, -.390], [0., .0047, .0047, 0.])
        x = u + .004 + inset * np.clip(-u / .068, 0., 1.)
        loops.append(np.column_stack([x, (.708 + front) / 2 + v, np.full_like(u, z)]))
    fixed("Crackle", "Pedestal").loft(loops)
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


def pedestal(assembly, fixed, fascia):
    """Microphone clip, coiled lead, ashtray, shutoff and selector on the floor plinth."""
    # 0395, 0407 and the navigator close-ups put the crown 27 mm
    # forward of the cord outlet. Tilt the grip, clip and grille together.
    p = np.array([.0346, .5518, -.21494])
    up = Z + .241 * Y + .016 * X
    up /= np.linalg.norm(up)
    inward = unit(np.cross(up, X))
    basis = (np.cross(inward, up), inward, up)
    fixed("HardRubber").box(p + .021 * inward - .029 * up, (.046, .028, .038), .005, 3, basis)
    for side in (-1, 1):
        fixed("HardRubber").box(p + side * .021 * X - .017 * up, (.005, .024, .043), .002, 3, basis, bevel=.001)
    fixed("BlackGloss", "Microphone").loft([
        p + z * up + np.outer(u, X) + np.outer(v, inward)
        for z, w, d in ((-.063, .025, .015), (-.058, .030, .021), (.005, .029, .020),
                        (.035, .035, .024), (.049, .037, .025), (.054, .037, .025), (.057, .034, .022))
        for u, v in [rounded(w, d, min(.010, .48*d), 5).T]
    ])
    fixed("Retainer").box(p - .014 * inward - .042 * up, (.041, .006, .010), .003, 3, basis, bevel=.001)
    fixed("Retainer").box(p - .011 * inward - .026 * up, (.020, .003, .055), .005, 3, basis)
    for dz in np.linspace(.006, .046, 14):
        fixed("Charcoal").bar(p - .013 * X - .012 * inward + dz * up, p + .013 * X - .012 * inward + dz * up, .001, 8)
    fixed("HardRubber").box(p - .011 * inward + .050 * up, (.030, .004, .009), .002, 3, basis)
    # Polished metal across the crown, with a rolled lip and parallel
    # grille slots. The push bar projects above the grille on the front.
    top = p + .057 * up
    fixed("SatinNickel", "MicCap").box(top, (.031, .020, .0014), .009, 5,
                                    (X, inward, up), .0006)
    for y in np.linspace(-.008, .008, 11):
        w = .014 - 75 * y**2
        q = top + y * inward + .00072 * up
        fixed("HardRubber", "MicSlots").bar(q - w * X, q + w * X, .00042, 7)
    fixed("Retainer", "Talk").box(p - .014 * inward + .026 * up,
                                    (.018, .008, .012), .002, 3, basis, .001)
    fixed("Brushed", "MicInlay").loft([
        p + h * up - .0105 * inward + np.outer(x, X) + np.outer(y, inward)
        for h, w in ((-.057, .006), (-.053, .008), (-.008, .014))
        for x, y in [rounded(w, .0018, .0007, 2).T]])
    # The lead hangs below the handpiece and turns back up to the jack on its right.
    curve = smooth_curve([(.0368, .539, -.274), (.041, .538, -.336), (.044, .532, -.379),
                          (.106, .520, -.435), (.135, .536, -.417), (.124, .539, -.317),
                          (.117, .539, -.245), (.0993, .5764, -.1822),
                          (.0985, .594, -.176), (.09842, .59865, -.1673)], 552, samples_per_seg=160)
    u = np.linspace(0, 1, len(curve))
    end = np.minimum(u - .17, .825 - u)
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
    fixed("BlackGloss").sweep(cable, .0028, guides, 6)
    # The socket mounts in the right wall of the plinth. The front
    # edge of its nut just clears the rolled corner in 0407 and 0409.
    seat = np.array([.08242, .59865, -.16095])
    fixed("Brass", "MicJack").revolve(seat, X, [
        (-.002, .0072), (.0006, .0075), (.001, .0061), (.001, .0047)], 18)
    fixed("SatinNickel", "JackNut").revolve(seat, X, [
        (.0009, .0065), (.0027, .0065), (.0031, .0059)], 6)
    plug = fixed("BlackGloss", "MicPlug")
    plug.revolve(seat, X, [(.0028, .0044), (.004, .0048), (.015, .0047),
                           (.018, .0044), (.019, .0032)], 16)
    plug.revolve(seat + .016*X, -Z, [(-.003, .0037), (.0018, .00436),
                                    (.0042, .0048), (.0062, .0048), (.008, .0032)], 16)
    ignition_placard(assembly, fixed, fascia)
    for name, text, x, z, w, h in (
        ("Jack", "MIKE\nJACK", .0625, -.16135, .025, .009),
        ("Category", "THE MARKINGS AND PLACARDS INSTALLED IN\n"
         "NORMAL CATEGORY\nNO ACROBATIC MANEUVERS INCLUDING\nSPINS APPROVED",
         .0285, -.332, .106, .050),
        ("Utility", "UTILITY CATEGORY\nSPIN RECOVERY\nFLIGHT INTO KNOWN ICING CONDITIONS\nDAY - NIGHT - VFR - IFR", .0285, -.371, .106, .028),
        ("Shutoff", "FUEL SHUTOFF\nPULL OFF", .042, -.426, .042, .013),
    ):
        upper = name == "Jack"
        # The lower silk screen slopes towards the trim slot, following
        # the measured change in depth between category and utility lines.
        slope = .14 if upper else -.126
        y = .59111 if upper else .52852 - .126 * z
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
        retaining_screw(fixed, np.array([x, .572, -.403]), -Y, .0032)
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
        x -= 2.42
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
    for i, (left, text) in enumerate(lines):
        path = fascia + "/Placards/Ignition" + (str(i) if i else "")
        z = -152.72 - 3.02 * i
        centre = face((38.6 + left) / 2, z, .25)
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
    for side in (-1, 1):
        for y in (-.008, .008):
            track.box(fuel + .026 * side * X + y * along + .0033 * normal, (.033, .0006, .0028), axes=axes)
        track.box(fuel + .043 * side * X + .0033 * normal, (.003, .0006, .018), axes=axes)
        track.box(fuel + .010 * side * X + .025 * along + .0033 * normal, (.003, .0006, .034), axes=axes)
    track.box(fuel + .042 * along + .0033 * normal, (.022, .0006, .003), axes=axes)
    legends = ((-.051, 0, "LEFT\n26.5 GAL.\nLEVEL\nFLIGHT\nONLY"), (0, .047, "BOTH"), (.052, 0, "RIGHT\n26.5 GAL.\nLEVEL\nFLIGHT\nONLY"),
               (.022, .044, "ALL FLIGHT\nATTITUDES"), (-.022, .044, "TAKEOFF\nLANDING"))
    for i, (x, y, text) in enumerate(legends):
        name = fascia + f"/Placards/Fuel{i}"
        assembly.display(name, np.zeros(3), .014, .023 if y == 0 else .008, text)
        mesh = assembly.meshes[name]
        points = mesh.points[0]
        points[:] = (fuel + .0034 * normal + np.outer(points[:, 0] + x, X)
                     + np.outer(points[:, 2] + y, along))
        mesh.normals[0][:] = normal
    for x, y, spread in ((.0105, -.042, .0595), (-.002, -.005, .025)):
        for sign in (-1, 1):
            retaining_screw(fixed, fuel + (x + sign * spread) * X + y * along + .003 * normal,
                            normal, .003)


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
    face = np.cross(across, rise)
    plate = pedal("Scuffed", "Charcoal")
    sections = []
    for h, width in [(-77, 105), (-75, 115), (-68, 120), (-12, 120),
                     (54, 98), (61, 98), (67, 92), (70, 80)]:
        u, v = rounded(width, 15, 3, 3).T
        sections.append(pivot + .001*((h-28.65)*rise + np.outer(u, across) - np.outer(v+10, face)))
    plate.loft(sections)
    for row, pitch in enumerate((.02965, .0269, .02448)):
        for col in (-1.5, -.5, .5, 1.5):
            p = pivot + col*pitch*across + (row-1)*.02865*rise
            frame = (across, -face, rise)
            pedal("Retainer", "WornEdges").box(p-.002*face, (pitch-.002, .004, .026),
                                                .0035, 2, frame, .001)
            pedal("Scuffed", "Pads").box(p, (pitch-.005, .003, .023), .003, 2, frame, .001)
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
    pedal("Scuffed", "Heel").box(heel, (.120, .037, .034), .007, 4, axes, .004)
    for sign in (-1, 1):
        pedal("Retainer").box(heel + sign*.059*axes[0] - .006*aft, (.003, .037, .034), .001, 2, axes)
    for z in (-.009, 0, .009):
        pedal("Tread", "HeelRibs").box(heel + z*up + .018*aft, (.110, .004, .005),
                                       .0015, 2, axes, .001)

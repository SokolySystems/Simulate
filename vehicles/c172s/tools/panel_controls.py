"""Avionics stack, lower switch panel, sculpted yokes, pedestal controls and pedals."""

import numpy as np
from cabin_stations import FLOOR, to_survey, tread_centre
from lower_pedestal import pedestal
from switch_panel import legend, washer
import panel_sheet
import pilot_wheel
import pilot_lead
import tread_wear
import flap_gate
import trim_pedestal
from fuel_selector import selector
from surfaces import (
    X,
    Y,
    Z,
    catmull_rom,
    knurl_grip,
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
        pilot_lead.build(assembly, slide, joints[0], wheel_turn, parked=parked_lead)
    else:
        passenger_lead(slide)
    wheel_pad(group, wheel, center, side)
    wheel_switches(assembly, group, wheel, center, side, joints)


def wheel_pad(group, wheel, center, side):
    """Two distinct pad moulds and castings, with the passenger jack wells below."""
    if side < 0:
        pilot_wheel.pad(group, wheel, center)
        return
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
    group("HubLeather").loft(passenger_sections(wheel, hub, shield))
    pad_pressing(group, hub + .00347*Y)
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
    if side < 0:
        pilot_wheel.casting(wheel, center)
        pilot_wheel.trim(group, center)
        pilot_wheel.cover(group, center)
        pilot_wheel.disconnect(assembly, group, center, joints)
        return
    frames = passenger_casting(wheel, center)
    for hand in (-1, 1):
        cap, across, normal, tangent = frames[hand]
        size = (.02214, .002, .03407)
        if hand > 0:
            size = (.02285, .002, .03399)
            transmit_switch(group, wheel, cap, across, tangent, normal)
        group("SwitchHead", "CapPlates").box(cap + .0009 * normal, size,
                                       .004, 4, (across, -normal, tangent), .0006)


def passenger_sections(wheel, hub, shield):
    """Rolled cover set back from the passenger mounting boss."""
    casting = ((.019, .42), (.003, .62), (-.020, .86), (-.029, .91))
    wheel.loft(np.array([hub + y*Y + r*shield for y, r in casting]))
    travel = (0., .25, .66, .80, .91, .95, 1., 1.)
    scales = (.935, .995, 1., .982, .96, .92, .89, .84)
    stations = (.028, .032, .047, .052, .055, .057, .058, .0583)
    rings = []
    for y, r, t in zip(stations, scales, travel):
        loop = hub + r*shield
        x, _, z = (loop - (hub-.0046*Z+.0108*X)).T
        loop[:, 0] -= .00124*np.clip((x-.010)/.034, 0, 1)
        loop[:, 2] -= .00142*np.clip((z-.003)/.060, 0, 1) + .00023*np.clip(-z/.048, 0, 1)
        rings.append(loop - (y-t*.00347)*Y)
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


def grip_sections():
    """Passenger casting, in mm and degrees from the hub through each horn."""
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
    return passenger


def grip_section(center, hand, station, dimensions):
    """Orient one cross-section of the casting and return the frame of its cap."""
    x, y, z, bend, slope, depth, width = dimensions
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
    cap += turn * ((.006*X + .001*Y) if hand < 0 else (-.003*X + .008*Z))
    tangent = Y * np.cos(a) + Z * np.sin(a)
    across = hand * Z * np.cos(b) - X * np.sin(b)
    if hand < 0 and turn > 0:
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
    if hand < 0:
        # Opposite elbow is seen from behind the bar in 0395.
        dip = np.interp(station, [0, 1, 3, 5, 7, 9], [0., 2., 2., 4., 3., 0.])
        cap += .001 * dip * (-Z - .28 * X + .3 * Y)
        cap, tangent, across = inner_grip(station, cap, tangent, across)
        cap += turn * (.0031 * Z + .0025 * X)
    if hand > 0 and turn > 0:
        # Crossfall of the blank cap and the switch rail behind it.
        tangent = unit((1 - turn) * tangent + turn * np.array([-.3359, .7742, .5364]))
        across = (1 - turn) * across - turn * np.array([.9207, .1498, .3603])
        across = unit(across - np.dot(across, tangent) * tangent)
        cap += turn * np.array([.0012, .003, -.0012])
        depth -= 3. * turn
        width -= 5. * turn
    if hand > 0 and station < 10:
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
    if hand > 0:
        width -= np.interp(station, [0, 1, 2, 4, 6], [10., 8., 3., 1., 0.])
    u, v = rounded(.001 * depth, .001 * width, .005 if station < 8 else .0078, 6).T
    ring = cap + np.outer(u, tangent) + np.outer(v, across)
    if hand < 0:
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


def passenger_casting(wheel, center):
    """One casting from switch to switch, with the long flats easing into the boss."""
    frames, halves = {}, {}
    for hand in (-1, 1):
        loops = []
        for i, dimensions in enumerate(grip_sections()):
            ring, cap, across, tangent = grip_section(center, hand, i, dimensions)
            loops.append(ring)
        halves[hand] = np.array(loops)
        frames[hand] = cap, -across, np.cross(-across, tangent), tangent
    # The section frame reverses across the shaft. Pair the upper
    # shoulders and the lower heels before rounding the stations.
    halves[-1] = halves[-1][::-1, ::-1]
    u,v = rounded(.042,.051,.005,6).T
    bridge = center - .020*Y - .031*Z + np.outer(u,Y) + np.outer(v,Z)
    rings = np.stack([*halves[-1], bridge, *halves[1]])
    near = .75 * rings[:-1] + .25 * rings[1:]
    far = .25 * rings[:-1] + .75 * rings[1:]
    sweep = np.stack((near, far), axis=1).reshape(-1, *rings.shape[1:])
    wheel.loft(np.concatenate((rings[:1], sweep, rings[-1:])))
    return frames


def power_controls(assembly, fixed, fascia, power_travel, flap_step, early_paddle):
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

    flap_gate.build(assembly, fixed, fascia, flap_step, early_paddle)
    legend(assembly, "Flaps", "AVOID SLIPS WITH", 176.9, -108.04, 41.3, 4.1, .5936)
    legend(assembly, "FlapsExtended", "FLAPS EXTENDED", 176.9, -112.4, 41.3, 4.1, .5936)


def trim_controls(assembly, fixed, fascia, trim_pointer_m, trim_turn, view):
    """Trim controls and floor pedestal below the switch shelf."""
    trim_pedestal.cover(fixed)
    trim_pedestal.wheel(assembly, fixed, trim_turn)
    trim_pedestal.scale(assembly, fixed, fascia, trim_pointer_m)
    pedestal(assembly, fixed, fascia, view)
    selector(assembly, fixed, fascia, left=view in ("1829", "1830"))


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
    plate = pedal("PedalBlack", "Charcoal")
    service = 1. if centre[0] < 0 else .55
    sections = []
    for h, width in [(-77, 105), (-75, 115), (-68, 120), (-27, 120), (-21, 120), (-16, 120), (-12, 120),
                     (54, 98), (61, 98), (67, 92), (70, 80)]:
        u, v = rounded(width, 15, 3, 3).T
        if centre[0] < 0:
            h += np.interp(h, [-77,-12,54,70], [-6,0,3,4.5])
        sections.append(pivot + .001*((h-28.65)*rise + np.outer(u, across) - np.outer(v+10, face)))
    first = len(plate.points)
    plate.loft(sections)
    tread_wear.throat(plate, first, pivot, rise, face, service)
    for row, pitch in enumerate((.02965, .0269, .02448)):
        for col in (-1.5, -.5, .5, 1.5):
            p = pivot + col*pitch*across + (row-1)*spacing*rise
            frame = (across, -face, rise)
            tread_wear.block(pedal, p, pitch, frame, row, col, service)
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
    tread_wear.heel_pad(pedal, heel, axes, port, service)

"""Analog 172S fascia and dual controls, referenced to the pilot's panel plane."""

import numpy as np
import panel_controls
import panel_sheet
import switch_panel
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

# See design/visual.md for source pixels, the offset datum and fitted travel.
DIAL_ORIGIN = np.array([-0.232, 0.599, 0.172])
CASE_DIAMETER = {"ThreeAndOneEighthInch": 0.079375, "TwoAndOneQuarterInch": 0.05715}
SHAPE = [
    (-0.488, 0.156),
    (-0.473, 0.243),
    (-0.438, 0.296),
    (-0.369, 0.328),
    (-0.258, 0.354),
    (-0.144, 0.364),
    (0, 0.368),
]
GLARE_STATIONS = (
    (0.552, 0.996, 0.012),
    (0.560, 1.0, 0.019),
    (0.60, 1.0, 0.018),
    (0.73, 1.015, 0.009),
    (0.851, 0.981, -0.017),
    # Stop inside the contoured sill. A straight extension all the way
    # to the cowling cuts through the outer retainer at both shoulders.
    (0.868, 0.951, -0.032),
)
FASCIA = "Cabin/InstrumentPanel"

# Dense symmetric centripetal Catmull-Rom curves shared with canopy.py.
SILL_KNOTS = np.array(SHAPE + [(-x, z) for x, z in reversed(SHAPE[:-1])], dtype=float)
SILL_TOP = smooth_curve(SILL_KNOTS, 65, samples_per_seg=12, alpha=0.5)
PANEL_TOP = smooth_curve(np.vstack((-panel_sheet.EDGE[:0:-1] * [1, -1], panel_sheet.EDGE)), 65)
PANEL_TOP[:, 1] += .014
GLARE_DECK = catmull_rom(GLARE_STATIONS[1:], samples_per_seg=6, alpha=0.5)

# Estimated command travel in metres and radians, from the available clearances
# on the trainer panel. Only the FDM decides the commanded value and direction.
COLUMN_TRAVEL_M = 0.069
WHEEL_TURN_RAD = 1.46
PEDAL_TRAVEL_M = 0.048
POWER_TRAVEL_M = 0.062
FLAP_STEP_M = 0.0067
TRIM_POINTER_M = 0.055
TRIM_TURN_RAD = 2 * np.pi


def glare_height(y, x):
    """Smooth glare-shield top Z at (y, x), shared with canopy.py sill returns."""
    ys, scales, rises = GLARE_DECK.T
    width = np.interp(y, ys, scales)
    rise = np.interp(y, ys, rises)
    across = np.asarray(x) / width
    face = np.interp(across, PANEL_TOP[:, 0], PANEL_TOP[:, 1])
    sill = np.interp(across, SILL_TOP[:, 0], SILL_TOP[:, 1])
    return face + (sill - face) * np.clip((np.asarray(y) - .610) / .190, 0, 1) + rise


def compass_binnacle(assembly):
    """Shared wet compass on the forward deck with a hood and deviation card (0414–0416)."""
    path = FASCIA + "/GlareShield/Compass"
    part = assembly.group(path)
    center = np.array([.0026, .6539, .36716])
    body = part("CompassBrown")
    # Round casting narrowing toward the windscreen. A separate window
    # masks the circular live face without rescaling or moving its UVs.
    casting = []
    # Allow for the rendered cylindrical tape. A cap directly behind
    # the opening clips the numerals, and narrow cheeks expose the rim.
    for y, w, h, r in ((.013, .065, .054, .016), (.021, .068, .054, .018),
                        (.043, .068, .054, .018), (.058, .062, .051, .018),
                        (.066, .050, .045, .020), (.076, .028, .025, .012)):
        u, v = rounded(w, h, r, 7).T
        casting.append(center + y * Y + np.outer(u, X) - np.outer(v, Z))
    body.loft(casting)
    # 0415 shows two openings. A broad mouth narrows to the window
    # 12 mm behind it. The inclined cheeks are visible in 0414.
    loops = []
    for y, w, h, r in ((.0135, .065, .054, .016), (.001, .063, .053, .016),
                       (-.008, .061, .052, .014),
                       (-.009, .059, .050, .013), (-.009, .054, .027, .003),
                       (-.0075, .053, .026, .003), (.001, .0364, .0232, .004),
                       (.0135, .043, .030, .007)):
        u, v = rounded(w, h, r, 6).T
        if r == .003:
            # Taper the two rims at the foot of the mouth (0415).
            u = u * (1 - .085 * (.5 - v / h))
        loops.append(center + y * Y + np.outer(u, X) + np.outer(v, Z))
    body.loft(loops, closed=True)
    body.box(center + .025 * Z + .004 * Y, (.044, .032, .006), .002, 4)
    # Arched overhang. Each end of the brim rolls down towards the cheek.
    loops = []
    for x in np.linspace(-.0293, .0293, 25):
        t = (x / .0293)**2
        u, v = rounded(.063 - .004 * t, .0034, .0015, 4).T
        loops.append(center + x * X + (.0288 - .0031 * t) * Z +
                     np.outer(u + .0107 + .047 * x, Y) + np.outer(v, Z))
    body.loft(loops)
    glass = assembly.group(path, "cabin_glass")("CoverGlass", "CoverGlass")
    glass.plate(center - .0006 * Y, .043, .028)
    assembly.display(FASCIA + "/Instruments/glareshield/compass", center, .048, .048)
    foot = center - .025 * Z
    part("HardRubber").box(foot + .029 * Y, (.049, .062, .016), .005, 4, bevel=.002)
    body.box(foot + .006 * Y, (.038, .021, .017), .003, 4)
    correction_card(assembly, part, path)
    for side in (-1, 1):
        retaining_screw(part, center + side * .019 * X - .0091 * Y + .018 * Z, -Y, .0016)


def correction_card(assembly, part, path):
    """Preprinted rows on the deviation card in 0415. Leave calibration fields blank."""
    center = np.array([.00309, .6396, .34364])
    # The correction plate leans back below the sloped window in 0415.
    across = np.array([1., -.022, .027])
    across /= np.linalg.norm(across)
    normal = np.array([.021, 1., .047])
    normal /= np.linalg.norm(normal)
    up = np.cross(across, normal)
    axes = (across, normal, up)
    part("Charcoal").box(center + .003 * normal, (.043, .007, .024), .0015, 4, axes, bevel=.001)
    part("Ivory").box(center - .0008 * normal, (.0402, .0008, .0219), axes=axes)
    ink = part("Charcoal")
    face = center - .00127 * normal
    for col in range(6):
        ink.box(face + (-.01385 + col * .00546) * across + .00144 * up, (.00017, .0001, .01822), axes=axes)
    for row in range(5):
        ink.box(face + (.01055 - row * .00455) * up, (.040, .00011, .00017), axes=axes)
    for row, words in enumerate(("FOR N 30 60 E 120 150", "STEER", "FOR S 210 240 W 300 330", "STEER", "DATE")):
        for col, word in enumerate(words.split()):
            x = -.01694 if col == 0 else -.01112 + (col - 1) * .00546
            name = path + f"/Card/R{row}C{col}"
            # The date goes in the short margin below the fourth row.
            z = -.00885 if row == 4 else .00828 - .00455 * row
            loc = face + x * across + z * up
            assembly.display(name, loc, .005 if col == 0 else .0047, .0024 if row == 4 else .0031, word)
            points = assembly.meshes[name].points[0]
            points[:] = loc + (points - loc) @ axes
            assembly.meshes[name].normals[0][:] = -normal
            assembly.metadata[name] = "Ivory", "display_surface", (), word


def annunciator_panel(part, glass):
    """Early 172S caution annunciator window + test/dim toggle above the right 6-pack."""
    c = np.array([-0.106, 0.604, 0.278])
    part("AnodizedBlack").box(c, (0.116, 0.007, 0.0170), 0.0025, 3, bevel=0.0012)
    part("DisplayOff").box(c - 0.0022 * Y, (0.108, 0.003, 0.0120), 0.0015, 2)
    # Five subtly tinted unlit caution segments (FUEL L/R, OIL, VAC, VOLTS).
    jewels = ("AmberJewel", "AmberJewel", "RedJewel", "AmberJewel", "RedJewel")
    for idx, mat in enumerate(jewels):
        kx = c[0] - 0.042 + idx * 0.021
        part(mat).box((kx, c[1] - 0.0034, c[2]), (0.0185, 0.0012, 0.0092), 0.001)
    # Glossy protective acrylic window over the annunciator strip.
    glass.plate(c - 0.0042 * Y, 0.108, 0.0120)
    for side in (-1, 1):
        retaining_screw(part, c + side * 0.054 * X - 0.0032 * Y, -Y, 0.0016)
    # Miniature TEST/DIM spring toggle beside the annunciator.
    tp = np.array([-0.036, 0.604, 0.278])
    part("Chrome").revolve(tp, -Y, [(0, 0.0046), (0.003, 0.0046), (0.0045, 0.0038)], 6)
    part("Chrome").bar(tp - 0.003 * Y, tp - 0.013 * Y, 0.0013, 10, tip=0.0020)


def deck_fold(x):
    """Station where the leather rolls under the metal foot strip."""
    return np.interp(x, [-.49, -.449, -.41, -.383, -.33, -.28, -.19, -.09, 0.,
                         .10, .20, .29, .334, .38, .406, .44, .49],
                     [.628, .654, .682, .708, .787, .818, .826, .787, .775,
                      .756, .757, .750, .735, .705, .676, .647, .628])


def deck_surface(y, x):
    """Return to the original sill and rolled lip beyond the low compass shelf."""
    depth = np.interp(y, [.56, .585, .625, .655, .716, .768, .81],
                      [0, .005, .017, .019, .023, .009, 0])
    taper = np.clip((.371 - np.abs(x)) / .300, 0., 1.)
    crown = (glare_height(y, x) + .007 * np.clip((.73 - y) / .13, 0, 1)
             - depth * taper**2 * (3 - 2 * taper))
    # 0414–17. The joint beneath the screw heads falls away at each
    # shoulder. Keep the lip, side returns and windscreen sill fixed.
    shelf = np.interp(abs(x), [0., .10, .145, .225, .30, .38, .47],
                      [.326, .328, .325, .322, .314, .295, .230])
    mix = np.interp(y, [.60, .62, .641, .727, .81], [0., .28, 1., 1., 0.])
    # Roll back into the sill before the 703 mm backing ends. Keep
    # the backing covered even where it curves away from the shroud.
    limit = np.interp(abs(x), panel_sheet.EDGE[:, 0], panel_sheet.EDGE[:, 1]) + .006
    profile = np.maximum(shelf, limit)
    # 0414 and 0417 show an asymmetric fall at the pilot's shoulder.
    deck = crown + (profile - crown) * mix * np.clip((.446 - abs(x)) / .073, 0, 1)
    fall = np.interp(x, [-.446, -.380, -.245, -.103, -.012, .145, .220, .300],
                    [0., -.0041, -.0017, .0058, -.0005, -.0011, .001, 0.])
    deck += fall * np.interp(y, [.60, .628, .672, .735], [0, 1, 1, 0])
    # The crown on the pilot side rolls down earlier. A high ridge
    # just aft of the washer would hide the outboard fixing in 0417.
    shoulder = np.interp(x, [-.48, -.436, -.397, -.38, -.34, -.247],
                         [0., .008, .015, .013, .010, 0.])
    deck -= shoulder * np.interp(y, [.535, .574, .60, .619, .642], [0., .65, 1., .82, 0.])
    # Beyond the seam the top must not climb back to the fuselage
    # loft. The front roll is just ahead of the two studded slots.
    flat = profile + fall * np.clip((.735 - y) / .063, 0., 1.)
    across = np.clip((.448 - abs(x)) / .07, 0., 1.)
    deck += (flat - deck) * across * np.clip((y - .706) / .021, 0., 1.)
    # The pilot demister sits on a falling apron past the screw row.
    # Keep the compass seat level. The copilot side carries the grille.
    apron = np.interp(x, [-.416, -.336, -.28, -.206, -.127, -.071, -.035],
                      [0., .010, .0222, .0183, .009, .002, 0.])
    deck -= apron * np.clip((y - .666) / .093, 0., 1.)
    # The port shelf continues towards the glass on a second, lower
    # slope. The outer edge must turn down before reaching the seal.
    drop = np.interp(x, [-.36, -.303, -.283, -.204, -.174, -.112],
                     [0., .015, .014, .0145, .0145, 0.])
    deck -= drop * np.clip((y - .759) / .035, 0., 1.)
    return deck - np.interp(y - deck_fold(x), [-.024, -.010, -.004, 0., .005, .011, .018],
                            [0., .0004, .0014, .003, .007, .016, .036])


def glare_shield(part):
    top = PANEL_TOP.tolist()
    # 0417 looks down the return. The shell overhangs the strip by
    # about 65 mm at the shoulder, rolling back up at the corner.
    x = PANEL_TOP[:, 0]
    stations = [.0, .20, .28, .332, .365, .397, .425, .460, .482]
    cy = np.interp(abs(x), stations, [.528, .525, .521, .516, .506, .495, .489, .498, .515])
    cy += np.interp(x, [.25, .332, .365, .397, .425, .46, .482],
                    [0., .005, .018, .034, .043, .036, .026])
    # Round the shoulder into the level centre without a ridge in silhouette.
    low = np.interp(abs(x), stations, [.309, .309, .309, .308, .304, .297, .286, .258, .224])
    low = np.convolve(np.pad(low, 1, mode="edge"), [.18, .64, .18], mode="valid") + .003
    # Around the starboard diffuser the underside of the brow lifts
    # before rolling down into the outer post.
    low += np.interp(x, [.26, .36, .43, .482], [0., .003, .012, .021])
    loops = []
    for theta in np.linspace(.08, np.pi / 2, 8):
        y = cy - .012 * np.cos(theta)
        middle = low + .0105
        r = .0105 * np.sin(theta)
        loops.append(np.vstack((np.column_stack([x, y, middle + r]),
                                np.column_stack([x, y, middle - r])[::-1])))
    # Blend into the existing deck while keeping the lamp in its channel.
    for t in (.35, .70):
        y = cy + t * (.560 - cy)
        upper = low + .021 + t * (deck_surface(.56, x) - low - .021)
        lower = low + t * (deck_surface(.56, x) - .030 - low) + t * np.clip(x - .335, 0., .112) * .26
        loops.append(np.vstack((np.column_stack([x, y, upper]),
                                np.column_stack([x, y, lower])[::-1])))
    # Space the sections by distance to the curved roll, concentrating
    # stations at the blend into the steep forward face.
    step = deck_fold(x)
    stations = [.56 + t * (step - .584) for t in np.linspace(0., 1., 12)]
    stations.extend(step + offset for offset in (-.017, -.010, -.006, -.003, 0., .003, .006, .011, .018))
    for y in stations:
        upper = np.column_stack([x, y, deck_surface(y, x)])
        lift = np.clip(x - .344, 0., .10) * .215 * np.clip((.654 - y) / .055, 0., 1.)
        lower = upper.copy()
        lower[:, 2] -= .030 - lift
        loops.append(np.vstack((upper, lower[::-1])))
    # The optical channel turns up inside the padded end. Its lower
    # surface clears the three ribs, including the two recessed screws.
    for i, loop in enumerate(loops):
        band = np.asarray(loop).copy()
        u, v = band[:, :2].T
        lift = np.interp(u, [.394, .43, .456, .482], [0., .007, .015, .022])
        band[:, 2] += lift * np.interp(v, [.508, .543, .58, .63], [.16, 1.08, 1.10, 0.])
        # The end of the pad bridges the diffuser. Its lower edge clears
        # the ribs and turns over the sheet before dropping into the sill.
        land = np.interp(v, [.550, .564, .580, .600, .622, .635, .650],
                         [0., .015, .016, .023, .038, .030, 0.])
        band[:, 2] += land * np.clip((u - .409) / .068, 0., 1.)
        # Round the port end all the way down to the sill. Keep the
        # inner edge over the first three lamp ribs. The padded side
        # is a continuation of the deck, with no intersecting end cap.
        shoulder = np.clip((-u - .399) / .083, 0., 1.)
        band[:, 0] -= .012 * shoulder**2
        band[:, 2] -= .006 * shoulder**3
        outer, inner = band[0], band[-1]
        bend = np.linspace(0., np.pi / 2, 6)[1:, None]
        spread = np.sin(bend)
        drop = 1. - np.cos(bend)
        extent = .009 * np.clip((i + 1) / 9, .15, 1.)
        height = .037 * np.clip((i + 2) / 11, .23, 1.)
        top_roll = outer - spread * extent * X - (spread * .53 + .47 * drop) * height * Z
        tuck = inner - spread * .001 * X - drop * .55 * height * Z
        loops[i] = np.vstack((top_roll[::-1], band, tuck))
    part("Vinyl", "Shroud").brow(loops, hard_sides=True)

    # Close the narrow gap behind the light carrier where the sheet meets
    # the underside of the roll, including the two steep end returns.
    cove = []
    for y in (.607, .622):
        high = [(x, y, z + .003) for x, z in top]
        low = [(x, y, z - .022) for x, z in reversed(top)]
        ring = np.array(high + low)
        ring[:, 1] += np.interp(ring[:, 0], [.312, .41, .482], [0., .009, .016])
        u = ring[:, 0].copy()
        ring[:, 0] += np.interp(u, [.37, .42, .46, .482], [0., .020, .032, .036])
        ring[:, 1] += np.interp(u, [.32, .4, .482], [0., .005, .006])
        cove.append(ring)
    part("Crackle", "Closeout").brow(cove, hard_sides=True)

    lip = np.array([(x, .556, z - .010) for x, z in top[3:-3]])
    # Right return measured on the carrier and the three transverse
    # ribs. Their inboard tips land farther forward than the rolled rim.
    lip = np.vstack([lip[lip[:, 0] < .312], [
        [.326, .5573, .307], [.373, .558, .302], [.407, .560, .295],
        [.425, .563, .291], [.436, .564, .286]]])
    part("Carrier").sweep(lip, 1., Y, section=rounded(.018, .014, .003, 4))
    part("LampStrip").sweep(lip - .007 * Z - .005 * Y, .0048, Y, 14)
    for p in lip[2::6]:
        retaining_screw(part, p - .009 * Y + .002 * Z, -Y, .0018)
    retaining_screw(part, np.array([.326, .5483, .3091]), -Y, .0018)
    # Short flush returns run forward under the brow to the end plates.
    for hand, p in ((-1, lip[0]),):
        mount = np.array([hand * .453, .604, .216])
        part("Carrier").box(mount, (.044, .005, .049), .017, 6, bevel=.001)
        retaining_screw(part, mount - .003 * Y - .016 * Z, -Y, .0018)
        # Turn under the brow in a flat channel, leaving only shallow
        # transverse flutes on the visible end of the lamp.
        turn = np.array([p - .005 * Y - .007 * Z, p + .012 * Y - .007 * Z,
                         mount - .016 * Y + .016 * Z, mount - .007 * Y + .012 * Z])
        part("Carrier").sweep(turn + .004 * Z, 1., X, section=rounded(.015, .006, .002, 3))
        part("LampStrip").sweep(turn, 1., X, section=rounded(.010, .004, .0016, 3))
        for i in range(3):
            q = mount - .006 * Y + (.012 - i * .008) * Z
            part("Nylon").box(q, (.036 - i * .004, .007, .006), .0028, 4, bevel=.002)
    right_lamp(part)
    starboard_return(part)
    deck_fittings(part)


def starboard_return(part):
    """The outer roll runs down behind the light and lands on the side ledge."""
    # Each horizontal section joins the aft tangent (0393, 0397) to
    # the inboard edge at the sheet. Keep the three rib faces exposed.
    courses = [
        (147, 508, 525, 592, 636), (151, 508, 528, 581, 636),
        (156, 508, 529, 576, 636), (183, 508, 529, 565, 636),
        (207, 501, 528, 553, 635), (226, 490, 527, 545, 634),
        (249, 471, 518, 533, 631), (269, 448, 505, 525, 626),
        (286, 426, 490, 523, 600), (300, 414, 469, 520, 583),
        (312, 406, 447, 520, 565),
    ]
    rings = []
    for z, left, right, aft, front in courses:
        width = right - left
        d = front - aft
        taper = np.interp(z, [147, 183, 207, 226, 249, 269], [0., 3., 9., 12., 9., 4.])
        ring = [(left, front - 4), (left + .50 * width, aft + .75 * d),
                (right - 13, aft + .26 * d), (right - 10, aft + .075 * d),
                (right - 7, aft), (right - 4, aft + 1),
                (right - 1, aft + 4), (right, aft + 8),
                (right - taper, front - 4), (right - taper - 4, front), (left + 4, front)]
        shift = np.interp(z, [147, 206, 235, 280], [0., 1., .9, 0.])
        rings.append([[.001 * (x + 1.6 * shift), .001 * (y - 3.0 * shift), .001 * z]
                      for x, y in ring])
    part("Vinyl", "Shroud").loft(rings)


def right_lamp(part):
    """Carrier, opal end and three moulded finger ribs from 0393, 0397 and 0411."""
    # Each section runs from the lip by the printed sheet to the rolled
    # edge. Below the last rib the opal insert tapers into a round end.
    along = .78 * X - .625 * Y
    def shell(material, sections, depth):
        rings = []
        for z, x, y, width in sections:
            u, v = rounded(width, depth, 1.4, 4).T
            relief = np.interp(z, [218, 236, 267, 290], [9., 14., 3., 1.])
            origin = [x + 1.9, y - 1.7, z] + relief * np.array([-1., -.51, .145])
            rings.append(.001 * (origin + np.outer(u, along) + np.outer(v, [.625, .78, 0.])))
        part(material).loft(rings)

    shell("Carrier", [(218, 513, 589, 6), (220, 511, 590, 21),
                      (225, 505, 589, 41), (235, 495, 588, 60),
                      (249, 482, 586, 72), (263, 467, 586, 72),
                      (278, 445, 587, 66), (290, 425, 590, 58),
                      (299, 404, 601, 35)], 5.)
    shell("Nylon", [(230, 493, 589, 5), (232, 492, 589, 17),
                    (236, 489, 589, 27), (248, 480, 581, 36),
                    (261, 464, 582, 37), (279, 441, 584, 40),
                    (293, 412, 594, 27)], 4.)
    for a, b in (((.4147, .605, .278), (.443, .556, .281)),
                 ((.429, .604, .269), (.461, .556, .272)),
                 ((.448, .606, .259), (.469, .552, .261))):
        # Rounded end faces roll back into the carrier.
        tip = np.array(b) + .00255 * X - .001 * Y
        part("Nylon").sweep([a, .45 * np.array(a) + .55 * tip - .004 * Y,
                             tip - .005 * X, tip + .0016 * Z, tip + .005 * Z + .002 * Y],
                            1., X + Y, section=rounded(.008, .0075, .003, 4))
    for xyz in ((.4343, .5543, .2875), (.469, .558, .268), (.4975, .5757, .2253)):
        retaining_screw(part, np.array(xyz), -Y, .0018)


def deck_fittings(part):
    """0414–0417. Shallow deck seam and the perforated plate to starboard."""
    def on_deck(x, y, dz):
        # Seat the seam and last washer on the same rolled shoulder
        # as the vinyl. At the tip the lateral offset reaches 12 mm.
        turn = np.clip((-x - .399) / .083, 0., 1.)
        return np.array([x - .012 * turn**2, y, deck_surface(y, x) + dz - .006 * turn**3])

    # The rolled metal foot is seen at grazing incidence in 0414–17.
    # It crosses the pilot side a little closer to the screw row.
    foot = [on_deck(x, deck_fold(x) + .001, .0007) for x in np.linspace(-.439, .439, 113)]
    part("Brushed", "FootStrip").sweep(foot, .00175, Z, 10)
    # The seam follows the sweep of the fixings on the pilot side.
    seam = [on_deck(x, np.interp(x, [-.474, -.44, -.38, -.246, -.103, -.016, .143, .39],
                                  [.640, .647, .654, .638, .636, .645, .651, .657]), .00185)
            for x in np.linspace(-.478, .417, 96)]
    part("HardRubber").sweep(seam, .0012, Y, 6)
    for x, y in ((-.472, .633), (-.3801, .6451), (-.2462, .6301), (-.1027, .6277), (-.0164, .6382),
                 (.1436, .6447), (.2225, .6431), (.295, .6451), (.3906, .6498)):
        p = on_deck(x, y, .0007)
        slope = (deck_surface(y, x + .001) - deck_surface(y, x - .001)) / .002
        n = (Z - slope * X) / np.hypot(1., slope)
        part("Washer").revolve(p, n, [(-.003, .0054), (.0006, .0057),
                                      (.0016, .0048), (.0016, .0031), (0, .0027)], 18, True)
        retaining_screw(part, p + .0005 * n, n, .0031)

    # Only the right side carries this screen. Drape the flange and
    # staggered rows of apertures over the same curvature as the deck.
    def skin(u, v, z):
        # The port end of the flange flares toward the aft screw.
        flare = .012 * np.clip((-u - .053) / .010, 0., 1.) * (.5 - v / .067)
        return np.array([on_deck(x + .111, y + .691, z) for x, y in zip(u - flare, v)])

    loops = []
    for width, depth, rise in ((.127, .067, -.003), (.127, .067, .0015),
                               (.125, .065, .0022), (.106, .049, .0022), (.106, .049, .001)):
        u, v = rounded(width, depth, .004, 4).T
        loops.append(skin(u, v, rise))
    part("Charcoal").loft(loops, closed=True)
    plate = []
    for x in np.linspace(.056, .166, 14):
        plate.append([on_deck(x, y, h) for y, h in (
            (.665, -.001), (.717, -.001), (.717, .0015), (.665, .0015))])
    part("Speaker").loft(plate)
    # A dark inset per perforation. Close its back with a shallow
    # pyramid, so even a cutaway view sees a closed shell.
    aperture = [(0, 1, 2), (0, 2, 3), (1, 0, 4), (2, 1, 4), (3, 2, 4), (0, 3, 4)]
    for row in range(11):
        for col in range(24):
            x = (col - 11.5 + .45 * (row % 2)) * .0042
            y = (row - 5) * .0041
            u = x + .0018 * np.array([-1, 0, 1, 0])
            v = y + .0018 * np.array([0, -1, 0, 1])
            base = on_deck(x + .111, y + .691, -.0001)
            part("AnodizedBlack").add([*skin(u, v, .002), base], aperture)
    for x, y in ((.044, .662), (.108, .661), (.168, .662), (.168, .690),
                 (.167, .719), (.114, .718), (.057, .718), (.052, .690)):
        # Countersink the retaining heads into the flange.
        rear = y - .00062 - .00037 * (x - .115) / .060
        retaining_screw(part, on_deck(x + .0002, rear, .00092), Z, .0019)

    # Low cable housing beside the compass in 0414 and 0417.
    base = on_deck(-.076, .703, .004)
    part("HardRubber").box(base, (.053, .043, .010), .007, 4, bevel=.0016)
    cable = catmull_rom([base + .002 * Z + .017 * X, on_deck(-.049, .693, .003),
                         on_deck(-.051, .672, .002), on_deck(-.054, .640, .0002)], 5)
    part("HardRubber").sweep(cable, .00165, Z, 8)

    # 0414 and 0416. The paired demister slots have two black studs and a
    # narrow rolled edge. The deck falls away rapidly beneath their ends.
    for side, x0, y0 in ((1, .2437, .7383), (-1, -.244, .804)):
        def slot(u, v, dz):
            return on_deck(x0 + u, y0 + v - side * .085 * u, dz)

        loops = []
        half = .062 if side == 1 else .058
        for u in np.linspace(-half, half, 22):
            width = .022 * np.sqrt(1 - (max(0., abs(u) - half + .009) / .0091)**2)
            v, h = rounded(width, .003, .001, 3).T
            loops.append([slot(u, b, z) for b, z in zip(v, h)])
        part("HardRubber", "Demisters").loft(loops)
        part("BluedSteel").sweep([slot(u, .002, .002) for u in np.linspace(-.047, .047, 14)],
                                   .0016, Z, 8)
        posts = (-.035, .037) if side == 1 else (-.0395, .040)
        # A raised wire bail bridges the buttons above the slot.
        ends = [slot(u, -.007, .010) for u in posts]
        part("BluedSteel").bar(*ends, .0018, 10)
        for u in posts:
            part("AnodizedBlack").revolve(slot(u, -.007, 0.), Z,
                [(0., .0055), (.008, .0055), (.011, .004), (.012, .002)], 14)
        for u in (-.048, .0435) if side > 0 else (-.0415, .0425):
            retaining_screw(part, slot(u, -.0099 if u > 0 else -.0055, .0014), Z, .0018)


def mount_instrument(assembly, part, path, center, face, case):
    """Leave a recessed well for the moving horizon behind the fixed scale."""
    aperture = face * case.get("aperture", 0)
    assembly.display(path, center, 2 * face, 2 * face, aperture=aperture)
    if case:
        assembly.instruments[path] = case
    if aperture:
        backing = assembly.group(path + "/Well")
        backing("HardRubber").bar(center + 0.002 * Y, center + 0.003 * Y, face, 48)


def turned_bezel(part, glass, center, radius, face, back_depth=0.0085):
    """P-38G-grade 72-segment multi-stepped turned bezel, burnished retainer and cover crystal."""
    # Inner bore runs from back_depth to -0.0092 (9.2 mm proud), with glass seated at -0.0062
    # (clear of tallest Indicate plate/hub at -0.0034).
    part("AnodizedBlack").revolve(
        center,
        Y,
        [
            (-0.0002, face - 0.0001),
            (-0.0055, face - 0.0001),
            (-0.0055, face + 0.0006),
            (-0.0069, face + 0.0006),
            (-0.0069, face + 0.0002),
            (-0.0085, face + 0.0008),
            (-0.0092, face + 0.0017),
            (-0.0092, radius - 0.0014),
            (-0.0086, radius - 0.0004),
            (-0.0074, radius + 0.0003),
            (-0.0020, radius + 0.0003),
            (-0.0018, radius + 0.0013),
            (-0.0004, radius + 0.0018),
            (back_depth, radius + 0.0018),
            (back_depth, face),
        ],
        72,
        True,
    )
    # Matte shadow bore liner + narrow burnished inner retaining lip.
    part("HardRubber").revolve(
        center,
        Y,
        [
            (-0.0053, face - 0.00015),
            (-0.0053, face + 0.00015),
            (-0.0003, face + 0.00015),
            (-0.0003, face - 0.00015),
        ],
        64,
        True,
    )
    part("Retainer").revolve(
        center,
        Y,
        [
            (-0.0082, face + 0.00055),
            (-0.0088, face + 0.00075),
            (-0.0088, face + 0.00135),
            (-0.0082, face + 0.00120),
        ],
        64,
        True,
    )
    # Flat anti-reflective cover glass crystal seated inside the machined groove.
    glass.disc(center - 0.0062 * Y, face + 0.00035, normal=-Y, n=64)


def knob(part, at, radius, length, marking=None):
    """Chrome shaft, diamond-knurled grip barrel and domed end cap."""
    p = np.asarray(at, dtype=float)
    end = p - Y * length
    part("AnodizedBlack").bar(p + 0.003 * Y, p - 0.0015 * Y, radius * 0.72, 16)
    part("Chrome").bar(p + 0.005 * Y, end + 0.009 * Y, 0.0029, 16)
    knurl_grip(part("HardRubber", "Knurls"), end + 0.0105 * Y, -Y, radius, 0.0102, teeth=22, rows=3, depth=0.00038)
    part("Yoke").revolve(
        end,
        -Y,
        [(0, radius * 0.88), (0.0008, radius * 0.80), (0.0012, radius * 0.50)],
        24,
    )
    if marking:
        assembly, path, text = marking
        assembly.display(path, end - 0.00135 * Y, radius * 1.22, radius * 0.72, text)


def dial_cases(assembly, part, glass, pack, equipment):
    """Fixed mounting hardware only. Indicate creates every mark, pointer and moving card."""
    spec = {item["id"]: item for item in pack["instruments"]}
    for layout in pack["layout"]:
        instrument = layout["instrument"]
        if instrument == "compass":
            continue
        case = spec[instrument]
        dx, dz = layout["offset_m"]
        center = DIAL_ORIGIN + dx * X + dz * Z
        radius = 0.5 * CASE_DIAMETER[case["bezel"]]
        face = radius * 0.86
        path = f"{FASCIA}/Instruments/{layout['slot']}/{instrument}"
        assembly_case = equipment["instruments"].get(layout["slot"], {})
        mount_instrument(assembly, part, path, center, face, assembly_case)
        # The removable instrument insert has six bores. An uninterrupted
        # back plate would obscure the altimeter's rotating pressure drums.
        on_insert = layout["slot"].startswith(("top_", "bottom_"))
        if on_insert:
            seat = center + 0.00030 * Y
            x0, x1 = max(-0.139, dx - 0.0475), min(0.139, dx + 0.0475)
            z0, z1 = (0, 0.095) if dz > 0 else (-0.090, 0)
            edge = np.array(
                [
                    DIAL_ORIGIN + 0.00030 * Y + x * X + z * Z
                    for x, z in ((x1, z1), (x0, z1), (x0, z0), (x1, z0))
                ]
            )
            part("InstrumentInsert").insert(seat, face * 0.97, edge)
        turned_bezel(part, glass, center, radius, face)
        profile_name = assembly_case.get("profile")
        if profile_name == "pictorial-attitude":
            part("Yoke").annulus(center - 0.0001 * Y, face * 0.995, 0.037, 64)
        for u, v in ((-1, -1), (1, -1), (1, 1), (-1, 1)):
            screw = center + radius * 0.86 * (u * X + v * Z)
            if v < 0 and profile_name == "slaved-hsi":
                label = "CRS" if u < 0 else "HDG"
                knob(part, screw, 0.0062, 0.021, (assembly, f"{FASCIA}/Placards/{label}", label))
            elif (u, v) == (-1, -1) and (
                profile_name == "pictorial-attitude" or instrument == "altimeter"
            ):
                knob(part, screw, 0.0062, 0.021)
            elif (u, v) == (-1, -1) and instrument == "clock":
                knob(part, screw + 0.008 * Y, 0.0044, 0.015)
            else:
                # Outside the insert the painted fascia sits 8 mm farther forward.
                retaining_screw(part, screw if on_insert else screw + 0.008 * Y)

    # Chamfered perimeter trim + 4 corner fasteners framing the removable 6-pack insert.
    ins_c = DIAL_ORIGIN + 0.0003 * Y + 0.0025 * Z
    for side in (-1, 1):
        part("Charcoal").box(ins_c + side * 0.1405 * X + 0.0038 * Y, (0.0032, 0.009, 0.189), 0.001)
    for vz, h_off in ((0.0965, 1), (-0.0915, -1)):
        part("Charcoal").box(
            DIAL_ORIGIN + 0.0041 * Y + vz * Z, (0.284, 0.009, 0.0032), 0.001
        )
    for sx in (-0.133, 0.133):
        for sz in (-0.084, 0.089):
            retaining_screw(part, DIAL_ORIGIN + sx * X + sz * Z + 0.0002 * Y, -Y, 0.0024)

    registration(assembly, part)
    nav_bays(assembly, part, glass, equipment["navigation"])


def registration(assembly, part):
    # The livery root supplies the lettering on this engraved strip.
    plate = np.array([-0.232, 0.605, 0.281])
    part("AnodizedBlack").box(plate, (0.062, 0.0045, 0.018), 0.0024, 3, bevel=0.0009)
    for side in (-1, 1):
        p = plate + 0.026 * side * X
        part("Chrome").bar(p, p - 0.0026 * Y, 0.00155, 12)
    assembly.display(FASCIA + "/Placards/Registration", plate - 0.0024 * Y, 0.043, 0.014, "REG")


def nav_bays(assembly, part, glass, receivers):
    """Fit the declared radio indicators. Only a course indicator has an OBS knob."""
    for i, case in enumerate(receivers):
        x, z = case["offset_m"]
        center = DIAL_ORIGIN + x * X + 0.003 * Y + z * Z
        part("Charcoal").box(center, (0.084, 0.012, 0.084), 0.013, 4, bevel=0.0025)
        face_center = center - 0.0075 * Y
        turned_bezel(part, glass, face_center, 0.0395, 0.034, back_depth=0.0105)
        path = f"{FASCIA}/Instruments/{case['slot']}/indicator"
        mount_instrument(assembly, part, path, face_center, 0.034, case)
        corners = [(1, -1), (1, 1), (-1, 1)]
        if "receiver" in case:
            knob(
                part,
                center - 0.0325 * (X + Z) - 0.007 * Y,
                0.0075,
                0.021,
                (assembly, f"{FASCIA}/Placards/Obs{i}", "OBS"),
            )
        else:
            corners.append((-1, -1))
        for u, v in corners:
            retaining_screw(part, center + 0.034 * (u * X + v * Z) - 0.007 * Y)


def build(assembly, pack, equipment):
    fixed = assembly.group(FASCIA)
    glass = assembly.group(FASCIA, "cabin_glass")("CoverGlass", "CoverGlass")
    panel_sheet.build(assembly, FASCIA, {})
    annunciator_panel(fixed, glass)
    dial_cases(assembly, fixed, glass, pack, equipment)
    panel_controls.radio_stack(assembly, fixed, FASCIA, equipment["radios"])
    # Keep the demonstrator's five pulls with its cluster, below the fuel dial.
    pulls = assembly.group(FASCIA + "/Breakers")
    for i in range(5):
        p = np.array([-.357 + i * .024, .608, -.006])
        pulls("AnodizedBlack").revolve(p, -Y, [(0, .0084), (.0045, .0084), (.007, .0072)], 6)
        pulls("Brushed").bar(p - .005 * Y, p - .010 * Y, .0062, 14)
        pulls("Selector").bar(p - .010 * Y, p - .0145 * Y, .005, 14)
        pulls("HardRubber").revolve(
            p - .014 * Y, -Y, [(0, .0052), (.0055, .0055), (.0068, .0048), (.0062, .002)], 16
        )


def build_controls(assembly, lid_angle=0.):
    """Both tails retain the lower switch panel, flight controls and pedals."""
    glare_shield(assembly.group(FASCIA + "/GlareShield"))
    compass_binnacle(assembly)
    fixed = assembly.group(FASCIA + "/Surround")
    switch_panel.fittings(assembly, fixed)
    for side in (-1, 1):
        panel_controls.yoke(assembly, fixed, side, COLUMN_TRAVEL_M, WHEEL_TURN_RAD)
    with switch_panel.inclined_fascia(assembly):
        switch_panel.lower_panel(assembly, fixed, lid_angle)
        panel_controls.power_controls(assembly, fixed, FASCIA, POWER_TRAVEL_M, FLAP_STEP_M)
    panel_controls.trim_controls(assembly, fixed, FASCIA, TRIM_POINTER_M, TRIM_TURN_RAD)
    panel_controls.pedals(assembly, PEDAL_TRAVEL_M)

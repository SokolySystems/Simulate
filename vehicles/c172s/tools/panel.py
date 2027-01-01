"""Analog 172S fascia and dual controls, referenced to the pilot's panel plane."""

import numpy as np
import switchgear
import auxiliary_panel
import coaming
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
    unit,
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
# 68.4 mm visible slot, 8.4 mm moving shoe, 2.5 mm each end.
# A normalized command spans -1 to +1, so perUnit is half the stroke.
TRIM_POINTER_M = 0.0275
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
                        (.043, .068, .054, .018), (.0603, .0682, .053, .018),
                        (.066, .050, .045, .020), (.076, .028, .025, .012)):
        u, v = rounded(w, h, r, 7).T
        # The back pair of tangencies on the casting flank the compass
        # in 0416 and 0417. The rolled front rim is square to the face.
        shoulder = float(y == .0603)
        casting.append(center + np.outer(y-.071*shoulder*u, Y) +
                       np.outer(u, X) - np.outer(v+.056*shoulder*u, Z))
    body.loft(casting)
    # 0415 shows two openings. A broad mouth narrows to the window
    # 12 mm behind it. The inclined cheeks are visible in 0414.
    loops = []
    for y, w, h, r in ((.0135, .065, .054, .016), (.001, .063, .053, .016),
                       (-.008, .061, .052, .014),
                       (-.009, .059, .050, .013), (-.009, .054, .027, .003),
                       (-.0075, .053, .026, .003), (.001, .0391, .0245, .004),
                       (.0135, .043, .030, .007)):
        u, v = rounded(w, h, r, 6).T
        if r == .003:
            # Taper the two rims at the foot of the mouth (0415).
            u = u * (1 - .085 * (.5 - v / h))
            foot = np.clip(.5 - v/h, 0, 1)
            station = y + foot*(.0022-.038*u)
            u = u - .00051*foot
            v = v - .0006*foot
        else:
            station = np.full_like(u,y)
            if r == .004:
                v = v + .00074
        loops.append(center + np.outer(station,Y) + np.outer(u, X) + np.outer(v, Z))
    body.loft(loops, closed=True)
    body.box(center + .025 * Z + .004 * Y, (.044, .032, .006), .002, 4)
    # Arched overhang. Each end of the brim rolls down towards the cheek.
    loops = []
    for x in np.linspace(-.0304, .0286, 25):
        t = (x / (.0304 if x < 0 else .0286))**2
        u, v = rounded(.063 - .004 * t, .0034, .0015, 4).T
        fore = np.clip(u/.030,0,1)*(1-t)
        loops.append(center + np.outer(x+.0006-.0016*fore, X) +
                     np.outer(v+.0283-.0035*t-.037*x-.00135*fore, Z) +
                     np.outer(u+.010+.007*x+.00165*fore, Y))
    body.loft(loops)
    glass = assembly.group(path, "cabin_glass")("CoverGlass", "CoverGlass")
    glass.plate(center - .0006 * Y, .043, .028)
    assembly.display(FASCIA + "/Instruments/glareshield/compass", center, .048, .048)
    foot = center - .025 * Z
    part("HardRubber").box(foot + .029 * Y, (.049, .062, .016), .005, 4, bevel=.002)
    body.box(foot + .006 * Y, (.038, .021, .017), .003, 4)
    correction_card(assembly, part, path)
    for side in (-1, 1):
        retaining_screw(part, center + side * .019 * X - .0091 * Y + .018 * Z, -Y, .0016, seated=True)


def correction_card(assembly, part, path):
    """Preprinted rows on the deviation card in 0415. Leave calibration fields blank."""
    center = np.array([.00266, .64292, .34391])
    # The correction plate leans back below the sloped window in 0415.
    across = np.array([1., -.0117, .0033])
    across /= np.linalg.norm(across)
    normal = np.array([.0115, 1., .0563])
    normal /= np.linalg.norm(normal)
    up = np.cross(across, normal)
    axes = (across, normal, up)
    # The black backing tapers back under the white card. The bottom
    # port corner, seen almost edge-on in 0417, belongs to this flange.
    bracket = []
    for depth, bevel in ((-.0005, .001), (.0005, 0.), (.0055, 0.), (.0065, .001)):
        u, v = rounded(.043-2*bevel, .024-2*bevel, .0015-bevel, 4).T
        # Flat seat at the face, flared mounting foot behind the card.
        foot = np.clip(v/.0105, 0., 1.) * min(1., max(0., (depth+.0005)/.001))
        bracket.append(center + np.outer(depth+.0043*foot, normal) +
                       np.outer(u*(1+.16*foot), across) - np.outer(v+.003*foot, up))
    part("Charcoal").loft(bracket)
    part("Ivory").box(center - .0008 * normal, (.03912, .0008, .02072), axes=axes)
    ink = part("Charcoal")
    face = center - .00127 * normal
    for col in range(6):
        ink.box(face + (-.01348 + col * .00531) * across + .00144 * up, (.00017, .0001, .01724), axes=axes)
    for row in range(5):
        ink.box(face + (.00993 - row * .0043) * up, (.0389, .00011, .00017), axes=axes)
    for row, words in enumerate(("FOR N 30 60 E 120 150", "STEER", "FOR S 210 240 W 300 330", "STEER", "DATE")):
        for col, word in enumerate(words.split()):
            x = -.01649 if col == 0 else -.01082 + (col - 1) * .00531
            name = path + f"/Card/R{row}C{col}"
            # The date goes in the short margin below the fourth row.
            z = -.00848 if row == 4 else .00784 - .0043 * row
            loc = face + x * across + z * up
            assembly.display(name, loc, .005 if col == 0 else .0047, .0024 if row == 4 else .0031, word)
            points = assembly.meshes[name].points[0]
            points[:] = loc + (points - loc) @ axes
            assembly.meshes[name].normals[0][:] = -normal
            assembly.metadata[name] = "Ivory", "display_surface", (), word


def annunciator_panel(assembly, part, glass):
    """Early 172S caution annunciator window + test/dim toggle above the right 6-pack."""
    c = np.array([-0.106, 0.604, 0.278])
    part("AnodizedBlack").box(c, (0.116, 0.007, 0.0170), 0.0025, 3, bevel=0.0012)
    part("DisplayOff").box(c - 0.0022 * Y, (0.108, 0.003, 0.0120), 0.0015, 2)
    # Mask lettering sits beneath a single smoked window. No warning
    # is energised by the material. Message groups follow MM 31-50-00.
    for key, receiver, dx, width, resin in (
        ("Fuel", "fuel", -36, 32, "AmberJewel"),
        ("Oil", "oil", -7, 23, "RedJewel"),
        ("Vac", "vacuum", 15, 18, "AmberJewel"),
        ("Volts", "volts", 35, 18, "RedJewel"),
    ):
        p = c + dx*.001*X - .0038*Y
        part(resin).box(p, (.001*width, .0006, .007), .00025)
        auxiliary_panel.window(assembly, "Placards/Caution"+key, p-.00034*Y, .001*width, .0046, receiver)
    # Glossy protective acrylic window over the annunciator strip.
    glass.plate(c - 0.0042 * Y, 0.108, 0.0120)
    for side in (-1, 1):
        retaining_screw(part, c + side * 0.054 * X - 0.0032 * Y, -Y, 0.0016, seated=True)
    # Miniature test/dim spring toggle beside the annunciator.
    tp = np.array([-0.036, 0.604, 0.278])
    for label, height in (("TST", .005), ("BRT", 0.), ("DIM", -.005)):
        auxiliary_panel.ink(assembly, "Test"+label, tp + .011*X - .001*Y + height*Z,
                            .010, .0037, label)
    part("Chrome").revolve(tp, -Y, [(0, 0.0046), (0.003, 0.0046), (0.0045, 0.0038)], 6)
    part("Chrome").bar(tp - 0.003 * Y, tp - 0.013 * Y, 0.0013, 10, tip=0.0020)


def deck_fittings(part):
    """0414–0417. Shallow deck seam and the perforated plate to starboard."""
    def on_deck(x, y, dz):
        return np.array([x, y, .001*coaming.height(1000*x, 1000*y)+dz])

    coaming.turn(part)
    seam = coaming.curve([(-514,659,392), (-498,675,401), *coaming.SCREWS], 6)
    part("HardRubber").sweep([.001*np.array([x, y+4.7, z+.55]) if x < -382 else
                              on_deck(x*.001, (y+8)*.001,
                                      .0007+.00145*np.exp(-((x+90)/26)**2))
                              for x, y, z in seam], .00145, Y, 6)
    # The rolled binding extends aft of the starboard screw row.
    binding = []
    for x, y, _ in seam:
        if x < 0 or x > 307:
            continue
        binding.append([on_deck(x*.001, (y+v)*.001, h*.001) for v,h in
                        ((-9,-2), (8,-2), (7,.54), (-7,2.78), (-9,2.4))])
    part("Charcoal", "DeckBinding").loft(binding)
    for x, y, _ in coaming.SCREWS:
        if x < -400:
            y -= 3.5
        p = on_deck(.001*x, .001*y, -.00145 if x < -400 else .0007)
        slope = (coaming.height(x+1, y) - coaming.height(x-1, y))/2
        n = (Z - slope * X) / np.hypot(1., slope)
        if x < -400:
            # 0417. The end cup seats on the rolled shoulder. The shelf
            # derivative here is the steep drop behind the shoulder.
            n = unit(Z-.105*X-.067*Y)
            p = np.array([-.473, .6885, .40425])
        part("Washer").revolve(p, n, [(-.003, .0054), (.0006, .0057),
                                      (.0016, .0048), (.0016, .0031), (0, .0027)], 18, True)
        retaining_screw(part, p + .0005 * n, n, .0031, seated=True)

    # Only the right side carries this screen. Drape the flange and
    # staggered rows of apertures over the same curvature as the deck.
    def skin(u, v, z):
        # The port end fans out toward the screw nearest the compass.
        # Carry both edges, the inset and all the holes on the same
        # tapered stamping. The rear edge follows the binding (0416).
        a, t = .5 + u/.127, .5 + v/.0695
        x = .042 + .017*t + a*(.118 - .013*t)
        y = .7275 + .0025*a + t*(.058 + .009*a)
        return np.array([on_deck(i, j, z) for i, j in zip(x, y)])

    loops = []
    for width, depth, rise in ((.127, .0695, -.003), (.127, .0695, .00145),
                               (.125, .0675, .0022), (.106, .049, .0022), (.106, .049, .001)):
        u, v = rounded(width, depth, .004, 4).T
        loops.append(skin(u, v, rise))
    part("Charcoal").loft(loops, closed=True)
    plate = []
    for x in np.linspace(-.055, .055, 14):
        corners = skin(np.full(4, x), np.array([-.026,.026,.026,-.026]), 0.)
        corners[:,2] += [-.001, -.001, .0015, .0015]
        plate.append(corners)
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
            base = skin(np.array([x]), np.array([y]), -.0001)[0]
            part("AnodizedBlack").add([*skin(u, v, .002), base], aperture)
    for x, y in ((.0478,.7318), (.0994,.7324), (.1541,.7331), (.1571,.7584),
                 (.1586,.789), (.1097,.7845), (.0644,.7805), (.0565,.754)):
        retaining_screw(part, on_deck(x, y, .00092), Z, .0019, seated=True)

    # Low cable housing beside the compass in 0414 and 0417.
    base = on_deck(-.076, .781, .004)
    part("HardRubber").box(base, (.053, .043, .010), .007, 4, bevel=.0016)
    cable = catmull_rom([base + .002 * Z + .017 * X, on_deck(-.049, .771, .003),
                         on_deck(-.051, .750, .002), on_deck(-.054, .718, .0002)], 5)
    part("HardRubber").sweep(cable, .00165, Z, 8)

    # 0414 and 0416. The paired demister slots have two black studs and a
    # narrow rolled edge. The deck falls away rapidly beneath their ends.
    demister(part, 1)
    demister(part, -1)


def demister(part, side):
    """Crowned demister pressing with a raised bail and two button ends."""
    def land(u, v, dz):
        if side > 0:
            # Follow the translucent lip on the rolled shelf. Both ends of
            # the slot sit on the same pressing as the adjacent seal.
            x = .245 + u
            lip = coaming.retainer(1000*x)
            y = .001*lip[1] - .0165 + v
            z = coaming.deck_top(lip, y*1000, coaming.deck_back(1000*x))
            return np.array([x, y, z*.001+dz+.0004]) - coaming.DECK
        # The port aperture bridges the falling plenum. Locate the
        # embossing from the fixed bead without touching the glass.
        x = -.234 + u
        lip = .001*coaming.retainer(1000*x)
        y = .878 + .014*u + v
        z = .001*coaming.deck_top(1000*lip, 1000*y, coaming.deck_back(1000*x))
        return np.array([x, y, z+dz+.00035]) - coaming.DECK

    loops = []
    half = .0675 if side > 0 else .0795
    for u in np.linspace(-half, half, 22):
        width = .022 * np.sqrt(1 - (max(0., abs(u) - half + .009) / .0091)**2)
        depth = .005 if side > 0 else .024
        v, h = rounded(width, depth, .001, 3).T
        loops.append([land(u, b, z-.5*depth+.0015) for b, z in zip(v, h)])
    part("HardRubber", "Demisters").loft(loops)
    span = .047 if side > 0 else .061
    part("BluedSteel").sweep([land(u, .002, .002) for u in np.linspace(-span, span, 14)],
                              .0016, Z, 8)
    posts = (-.042, .045) if side > 0 else (-.048, .037)
    offset = -.0005 if side > 0 else .0012
    ends = [land(u, offset, .010 if side > 0 else .006) for u in posts]
    part("BluedSteel").bar(*ends, .0018, 10)
    for u in posts:
        profile = [(0., .0055), (.007, .0061), (.011, .005), (.012, .0025)]
        if side < 0:
            profile = [(0.,.007),(.002,.0075),(.004,.0065),(.006,.0065),
                       (.008,.006),(.009,.004),(.010,.002)]
        part("AnodizedBlack", "DemisterStuds").revolve(land(u,offset,0.), Z, profile, 16)
    for u in (-.048, .0435) if side > 0 else (-.052, .051):
        retaining_screw(part, land(u, -.0099 if u > 0 else -.0055, .0014), Z, .0018, seated=True)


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
    """48-segment multi-stepped turned bezel, burnished retainer and cover crystal."""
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
        48,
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
        48,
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
        48,
        True,
    )
    # Flat anti-reflective cover glass crystal seated inside the machined groove.
    glass.disc(center - 0.0062 * Y, face + 0.00035, normal=-Y, n=48)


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
        if instrument == "compass" or layout["slot"].startswith("aux_"):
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
            else:
                # Outside the insert the painted fascia sits 8 mm farther forward.
                retaining_screw(part, screw if on_insert else screw + 0.008 * Y, seated=True)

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
            retaining_screw(part, DIAL_ORIGIN + sx * X + sz * Z + 0.0002 * Y, -Y, 0.0024, seated=True)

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
            retaining_screw(part, center + 0.034 * (u * X + v * Z) - 0.007 * Y, seated=True)


def build(assembly, pack, equipment):
    fixed = assembly.group(FASCIA)
    glass = assembly.group(FASCIA, "cabin_glass")("CoverGlass", "CoverGlass")
    panel_sheet.build(assembly, FASCIA, {})
    annunciator_panel(assembly, fixed, glass)
    auxiliary_panel.bank(assembly, fixed, glass)
    dial_cases(assembly, fixed, glass, pack, equipment)
    panel_controls.radio_stack(assembly, fixed, FASCIA, equipment["radios"])
    # Separate avionics breaker panel under the two rows of small cases.
    pulls = assembly.group(FASCIA + "/Breakers")
    pulls("Charcoal", "BusPlate").box((-.384, .604, .005), (.173, .006, .040), .002)
    auxiliary_panel.ink(assembly, "AvionicsBus", (-.384, .6007, .020), .091, .006, "AVIONICS CIRCUIT BREAKERS")
    for i, text in enumerate(("GPS", "NAV 1", "NAV 2", "ADF", "XPDR")):
        p = np.array([-.452 + i * .028, .601, .005])
        auxiliary_panel.ink(assembly, f"BusPull{i}", p - .0003*Y - .012*Z, .020, .005, text)
        pulls("AnodizedBlack").revolve(p, -Y, [(0, .0084), (.0045, .0084), (.007, .0072)], 6)
        pulls("Brushed").bar(p - .005 * Y, p - .010 * Y, .0062, 14)
        moving, _ = switchgear.breaker(assembly, switchgear.EARLY[i], p, .010)
        moving("Selector", "Shank").bar(p - .010 * Y, p - .0145 * Y, .005, 14)
        moving("HardRubber", "Cap").revolve(
            p - .014 * Y, -Y, [(0, .0052), (.0055, .0055), (.0068, .0048), (.0062, .002)], 16
        )


def build_controls(assembly, lid_angle=0., *, parked_lead=False, pedestal_view=None, early_paddle=False):
    """Both tails retain the lower switch panel, flight controls and pedals."""
    brow = assembly.group(FASCIA + "/GlareShield")
    coaming.padding(brow)
    coaming.lamps(brow)
    deck_fittings(brow)
    compass_binnacle(assembly)
    fixed = assembly.group(FASCIA + "/Surround")
    switch_panel.fittings(assembly, fixed)
    for side in (-1, 1):
        panel_controls.yoke(assembly, fixed, side, COLUMN_TRAVEL_M, WHEEL_TURN_RAD,
                            parked_lead=parked_lead)
    with switch_panel.inclined_fascia(assembly, lid_angle):
        switch_panel.lower_panel(assembly, fixed)
        panel_controls.power_controls(assembly, fixed, FASCIA, POWER_TRAVEL_M, FLAP_STEP_M, early_paddle)
    panel_controls.trim_controls(assembly, fixed, FASCIA, TRIM_POINTER_M, TRIM_TURN_RAD, pedestal_view)
    panel_controls.pedals(assembly, PEDAL_TRAVEL_M)

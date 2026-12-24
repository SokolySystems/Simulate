"""Analog 172S fascia and dual controls, referenced to the pilot's panel plane."""

import numpy as np
import panel_controls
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
DIAL_ORIGIN = np.array([-0.232, 0.599, 0.222])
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
TOP_KNOTS = np.array(SHAPE + [(-x, z) for x, z in reversed(SHAPE[:-1])], dtype=float)
PANEL_TOP = smooth_curve(TOP_KNOTS, 65, samples_per_seg=12, alpha=0.5)
GLARE_DECK = catmull_rom(GLARE_STATIONS[1:], samples_per_seg=6, alpha=0.5)

# Estimated command travel in metres and radians, from the available clearances
# on the trainer panel. Only the FDM decides the commanded value and direction.
COLUMN_TRAVEL_M = 0.069
WHEEL_TURN_RAD = 1.46
PEDAL_TRAVEL_M = 0.048
POWER_TRAVEL_M = 0.062
FLAP_STEP_M = 0.022
TRIM_POINTER_M = 0.055
TRIM_TURN_RAD = 2 * np.pi


def glare_height(y, x):
    """Smooth glare-shield top Z at (y, x), shared with canopy.py sill returns."""
    ys, scales, rises = GLARE_DECK.T
    width = np.interp(y, ys, scales)
    rise = np.interp(y, ys, rises)
    return np.interp(np.asarray(x) / width, PANEL_TOP[:, 0], PANEL_TOP[:, 1]) + rise


def compass_binnacle(part):
    """Sculpted aerodynamic compass housing, visor hood, compensation screws and card frame."""
    # Multi-station lofted rounded binnacle body seated cleanly behind compass face at y = 0.599.
    stations = [
        (0.601, 0.074, 0.070, 0.425, 0.026),
        (0.608, 0.080, 0.076, 0.426, 0.028),
        (0.630, 0.084, 0.080, 0.426, 0.030),
        (0.656, 0.084, 0.080, 0.425, 0.030),
        (0.674, 0.078, 0.074, 0.422, 0.028),
        (0.684, 0.062, 0.058, 0.418, 0.022),
    ]
    loops = []
    for y, w, h, zc, r in stations:
        sec = rounded(w, h, r, 6)
        loops.append(np.array([0.0, y, zc]) + np.outer(sec[:, 0], X) - np.outer(sec[:, 1], Z))
    part("Shroud").loft(loops)
    # Hooded front glare brow arching over the top of the compass bezel (clear of eye ray).
    hood_a = np.linspace(0.05 * np.pi, 0.95 * np.pi, 24)
    hood_outer = np.stack((0.0365 * np.cos(hood_a), 0.0365 * np.sin(hood_a)), axis=1)
    hood_inner = np.stack((0.0315 * np.cos(hood_a), 0.0315 * np.sin(hood_a)), axis=1)
    hood_loops = []
    for y_off, scale in ((0.004, 1.0), (-0.004, 1.01), (-0.011, 0.985)):
        ring = np.vstack((hood_outer * scale, hood_inner[::-1] * scale))
        hood_loops.append(
            np.array([0.0, 0.599 + y_off, 0.433]) + np.outer(ring[:, 0], X) + np.outer(ring[:, 1], Z)
        )
    part("Shroud").brow(hood_loops)
    # Contoured mounting pedestal pad with 4 corner screws.
    part("HardRubber").box((0, 0.634, 0.388), (0.112, 0.096, 0.014), 0.012, 4, bevel=0.003)
    for sx in (-1, 1):
        for sy in (0.600, 0.668):
            retaining_screw(part, np.array([sx * 0.044, sy, 0.395]), Z, 0.0028)
    # N-S / E-W compensation screws + brass-framed deviation card holder below compass.
    for sx in (-0.014, 0.014):
        part("Brass").bar((sx, 0.600, 0.395), (sx, 0.593, 0.395), 0.0024, 12)
    part("Brass").box((0, 0.596, 0.389), (0.046, 0.003, 0.013), 0.0015, 2)
    part("Placard").box((0, 0.5944, 0.389), (0.041, 0.0012, 0.0095), 0.001, 2)


def annunciator_panel(part, glass):
    """Early 172S caution annunciator window + test/dim toggle above the right 6-pack."""
    c = np.array([-0.106, 0.604, 0.328])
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
    tp = np.array([-0.036, 0.604, 0.328])
    part("Chrome").revolve(tp, -Y, [(0, 0.0046), (0.003, 0.0046), (0.0045, 0.0038)], 6)
    part("Chrome").bar(tp - 0.003 * Y, tp - 0.013 * Y, 0.0013, 10, tip=0.0020)


def body_outline():
    # Smoothly rounded lower body corners meeting the side kick panels.
    bottom = [
        (0.478, 0.080),
        (0.464, -0.070),
        (0.457, -0.104),
        (0.449, -0.115),
        (0.436, -0.120),
        (-0.436, -0.120),
        (-0.449, -0.115),
        (-0.457, -0.104),
        (-0.464, -0.070),
        (-0.478, 0.080),
    ]
    return PANEL_TOP.tolist() + bottom


def profile(assembly, part, glass):
    """Smooth dense-curve panel body, rolled padded vinyl glare shield, fascia & binnacle."""
    top = PANEL_TOP.tolist()
    body = body_outline()
    part("Shroud").loft([[(x, y, z) for x, z in body] for y in (0.614, 0.703)])

    # Painted aluminium fascia with a fine chamfered front border.
    fascia_base = [(x * 0.988, z - 0.007) for x, z in top] + [
        (0.476, 0.080),
        (0.466, 0.019),
        (-0.466, 0.019),
        (-0.476, 0.080),
    ]
    fascia_bevel = [(x * 0.985, z - 0.0085) for x, z in top] + [
        (0.473, 0.080),
        (0.463, 0.0205),
        (-0.463, 0.0205),
        (-0.473, 0.080),
    ]
    part("Panel").loft(
        [
            [(x, 0.6064, z) for x, z in fascia_bevel],
            [(x, 0.6078, z) for x, z in fascia_base],
            [(x, 0.6160, z) for x, z in fascia_base],
        ]
    )
    # Recessed fascia bay divider seams.
    for x in (-0.374, -0.001, 0.177):
        z = float(np.interp(x, PANEL_TOP[:, 0], PANEL_TOP[:, 1]))
        part("Charcoal").box((x, 0.6062, (z + 0.012) / 2), (0.0022, 0.0014, z - 0.026))

    glare_shield(part)
    compass_binnacle(part)
    annunciator_panel(part, glass)
    copilot(assembly, part)


def glare_shield(part, *, hard_sides=False):
    top = PANEL_TOP.tolist()
    # Glare shield: continuous 65-point spanwise x 33-station lengthwise padded vinyl shell
    # with an integrated rolled bullnose front lip, stopping cleanly at Y = 0.868 m.
    loops = []
    # Front rolled padded bullnose (y = 0.541..0.558) smoothly tangent to deck at y = 0.560.
    y_c, dz_c, r_y, r_z = 0.558, 0.0085, 0.017, 0.0105
    for theta in np.linspace(0.10, 0.5 * np.pi, 9, endpoint=False):
        y = y_c - r_y * np.cos(theta)
        width = 1.0 - 0.006 * np.cos(theta)
        dz_top = dz_c + r_z * np.sin(theta)
        dz_bot = dz_c - r_z * np.sin(theta)
        upper = [(x * width, y, z + dz_top) for x, z in top]
        lower = [(x * width, y, z + dz_bot) for x, z in reversed(top)]
        loops.append(upper + lower)
    for y, width, dz in GLARE_DECK:
        upper = [(x * width, y, z + dz) for x, z in top]
        lower = [(x * width, y, z + dz - 0.022) for x, z in reversed(top)]
        loops.append(upper + lower)
    part("Shroud").brow(loops, hard_sides=hard_sides)

    # Crisp stitched vinyl welt along the rolled front lip + underside lighting channel.
    part("Yoke").sweep([(x * 0.996, 0.545, z + 0.0145) for x, z in top], 0.0020, Y, 12)
    part("Charcoal").sweep([(x * 0.992, 0.566, z - 0.0045) for x, z in top], 0.0036, Y, 12)

    # Flush recessed defroster louver vents on top of the glare shield near the windscreen.
    for side in (-1, 1):
        vx = side * 0.215
        vy = 0.785
        vz = float(glare_height(vy, vx))
        # Local surface slope along X and Y.
        dz_dx = (float(glare_height(vy, vx + 0.02)) - float(glare_height(vy, vx - 0.02))) / 0.04
        dz_dy = (float(glare_height(vy + 0.02, vx)) - float(glare_height(vy - 0.02, vx))) / 0.04
        tx = np.array([1.0, 0.0, dz_dx])
        tx /= np.linalg.norm(tx)
        ty = np.array([0.0, 1.0, dz_dy])
        ty /= np.linalg.norm(ty)
        tn = np.cross(tx, ty)
        tn /= np.linalg.norm(tn)
        vc = np.array([vx, vy, vz]) + 0.0008 * tn
        part("AnodizedBlack").box(vc, (0.140, 0.036, 0.0035), 0.006, 3, (tx, ty, tn))
        part("HardRubber").box(vc + 0.0012 * tn, (0.126, 0.024, 0.0022), 0.004, 2, (tx, ty, tn))
        for k in np.linspace(-0.052, 0.052, 11):
            part("Charcoal").box(
                vc + k * tx + 0.0022 * tn, (0.003, 0.022, 0.0022), 0.0005, 1, (tx, ty, tn)
            )


def copilot(assembly, part):
    assembly.display(
        FASCIA + "/Placards/Smoking", (0.248, 0.605, 0.308), 0.115, 0.012, "SMOKING PROHIBITED"
    )
    # Copilot recessed glove-box outline + chrome push latch (clear of yoke shaft at x=0.268).
    part("Charcoal").box((0.382, 0.6055, 0.098), (0.112, 0.0016, 0.072), 0.006, 3)
    part("Panel").box((0.382, 0.6051, 0.098), (0.107, 0.0016, 0.067), 0.005, 3)
    part("Chrome").revolve((0.382, 0.605, 0.118), -Y, [(0, 0.0065), (0.003, 0.0065), (0.004, 0.005)], 16)
    part("AnodizedBlack").bar((0.382, 0.602, 0.118), (0.382, 0.6005, 0.118), 0.0038, 14)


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
    knurl_grip(part("HardRubber"), end + 0.0105 * Y, -Y, radius, 0.0102, teeth=22, rows=3, depth=0.00038)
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
        if instrument == "compass":
            continue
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
    for x in (-0.370, -0.009, 0.187, 0.412):
        top_z = 0.292 if x == 0.412 else 0.327
        for z in (0.032, 0.152, top_z):
            retaining_screw(part, np.array([x, 0.6062, z]), -Y, 0.0028)


def registration(assembly, part):
    # The livery root supplies the lettering on this shared engraved strip.
    plate = np.array([-0.232, 0.605, 0.328])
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
    profile(assembly, fixed, glass)
    dial_cases(assembly, fixed, glass, pack, equipment)
    panel_controls.radio_stack(assembly, fixed, FASCIA, equipment["radios"])


def build_controls(assembly):
    """Both tails retain the lower switch panel, flight controls and pedals."""
    fixed = assembly.group(FASCIA)
    panel_controls.lower_panel(assembly, fixed, FASCIA)
    for side in (-1, 1):
        panel_controls.yoke(assembly, fixed, side, COLUMN_TRAVEL_M, WHEEL_TURN_RAD)
    panel_controls.controls(
        assembly, fixed, FASCIA, POWER_TRAVEL_M, FLAP_STEP_M, TRIM_POINTER_M, TRIM_TURN_RAD
    )
    panel_controls.pedals(assembly, PEDAL_TRAVEL_M)

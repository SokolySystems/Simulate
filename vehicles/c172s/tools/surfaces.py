"""Small indexed meshes in airframe metres. One draw per finish and moving group."""

from collections import defaultdict

import numpy as np
import switchgear
import panel_print
import stencil
from pxr import Gf, Sdf, UsdGeom, UsdShade, Vt

X, Y, Z = np.identity(3)

# Approximate linear reflectance, metal fraction and perceptual roughness.
# Painted exterior parts use the livery's existing MatWhitePaint.
# Approximate moulded textures in metres. The shader averages the grain
# back to the finish colour once a pixel covers more than one pore.
GRAIN_PITCH_M = {
    "DoorTrim": 0.00081,
    "KickSatin": .000165,
    "CardFibre": .000125,
    "HolderPaper": .000215,
    "Headlining": .00046,
    "ConsoleIvory": .00046,
    "WeltGrey": .00023,
    "InstrumentInsert": 0.00052,
    "Shroud": 0.00075,
    "Yoke": 0.00045,
    "Liner": 0.00057,
    "WindowTaupe": 0.0008,
}
# Exact relief/pitch selectors shared with relief.wgsl. Compare at the
# precision of the USD float attribute to catch aliases on export.
POLISHED_SLEEVE_M = .006
WHEEL_HIDE_M = .00104
WHEEL_ENAMEL_M = .0065
COAMING_HIDE_M = .00102
FOLDED_VINYL_M = .00118
BENCH_HIDE_M = .0038
WRINKLE_PAINT_M = .00092
ANODIZED_M = .000105
PLATED_M = .00043
BOOT_WEAR_M = .00145
POCKET_GRAIN_M = .00196
COVER_FILM_M = .00316
COVER_PRINT_M = .00317
PHENOLIC_M = .00232
GUIDE_RUB_M = .00172
SPECIAL_FINISHES = {
    ("handled", POLISHED_SLEEVE_M): ("CastSleeve", "TurnedCollar", "BrightCollar",
                                     "BrightSteel", "WhiteChrome"),
    ("handled", PLATED_M): ("SwitchBat", "TurnedSteel", "NutBrass", "DarkChrome", "SteelNut"),
    ("handled", COVER_FILM_M): ("WindowVinyl",),
    ("handled", COVER_PRINT_M): ("SlipInk", "CardInk"),
    ("handled", BOOT_WEAR_M): ("PedalBlack",),
    ("handled", PHENOLIC_M): ("WheelPhenolic",),
    ("handled", GUIDE_RUB_M): ("GuideInset", "RimPlate"),
    ("handled", WHEEL_ENAMEL_M): ("WheelEnamel",),
    ("leather", WHEEL_HIDE_M): ("HubLeather",),
    ("leather", COAMING_HIDE_M): ("RollHide",),
    ("leather", FOLDED_VINYL_M): ("Vinyl", "CardVinyl"),
    ("leather", POCKET_GRAIN_M): ("Pocket",),
    ("leather", BENCH_HIDE_M): ("Leather",),
    ("crackle", WRINKLE_PAINT_M): ("SelectorInk", "FasciaInk", "PedestalInk", "Crackle"),
    ("crackle", ANODIZED_M): ("GateInk", "GateMetal", "GaugeInk", "BandInk"),
}
RESERVED_PITCHES = {(kind, np.float32(pitch)): names
                    for (kind, pitch), names in SPECIAL_FINISHES.items()}

# Finishes with a relief of their own in `relief.wgsl`, and the pitch of its pattern in metres.
RELIEF = {
    "PearlHide": ("leather", .005),
    **{name: key for key, names in SPECIAL_FINISHES.items() for name in names},
    "Webbing": ("webbing", 0.0020),
    "Strap": ("webbing", 0.0020),
    "StrapWarp": ("webbing", 0.0020),
    "Textile": ("tweed", 0.0026),
    "Carpet": ("fleece", .0024),
    "Binding": ("tweed", .00105),
    "SocketSteel": ("handled", .012),
    "BootResin": ("handled", .021),
    "Runner": ("handled", .019),
    "Panel": ("crackle", .00116),
    "BlackGlass": ("handled", .035),
    "DarkLCD": ("handled", .028),
    "GuidePatina": ("handled", .009),
    "MicSteel": ("handled", .013),
    "MicRib": ("handled", .008),
    "MicMesh": ("tweed", .00059),
    "TrayEnamel": ("crackle", .00078),
    "Scuffed": ("handled", 0.030),
    "Quilt": ("wrinkled", .057),

    "Pile": ("fleece", .0014),
    "Sheepskin": ("shearling", 0.00096),
    "SeatPile": ("shearling", 0.00098),
    "Speaker": ("tweed", 0.0018),
}

FINISHES = {
    "UnpoweredLCD": ((.113, .124, .083), .02, .34),
    "ScaleGreen": ((.036, .414, .097), .04, .42),
    "Headlining": ((.370, .366, .397), 0., .76),
    "PaintedIvory": ((.390, .386, .375), 0., .44),
    "RailPaint": ((.471, .465, .439), .025, .41),
    "WeltGrey": ((.242, .224, .218), 0., .68),
    "FrameGrey": ((.156, .149, .152), .03, .55),
    "ConsoleIvory": ((.405, .398, .395), .0, .34),
    "Pile": ((.266, .236, .219), 0., .93),
    "PostVinyl": ((.663, .655, .606), 0., .30),
    "Leather": ((.193, .174, .153), 0.0, .273),
    "PearlHide": ((.435, .417, .402), 0., .44),
    "Piping": ((0.24, 0.224, 0.205), 0.0, 0.72),
    "DoorTrim": ((.324, .310, .299), 0.0, 0.65),
    "Textile": ((0.380, 0.322, 0.285), 0.0, 0.93),
    "Carpet": ((.134, .124, .112), 0., .92),
    "LinkGrey": ((.339, .322, .304), .21, .55),
    "Cadmium": ((.791, .658, .309), .21, .42),
    "Insulation": ((.48, .32, .13), 0., .85),
    "CardFibre": ((.824, .821, .773), .0, .41),
    "HolderPaper": ((.672, .652, .577), .0, .59),
    "CoveredSheet": ((.849, .807, .702), 0., .279),
    "AgedSheet": ((.745, .645, .462), 0., .283),
    "WindowVinyl": ((.067, .079, .094), 0., .23),
    "SlipInk": ((.864, .836, .786), 0., .227),
    "CardInk": ((.889, .872, .824), 0., .234),
    "VinylLip": ((.117, .136, .155), 0., .19),
    "BrowFelt": ((.001, .0014, .002), 0., .96),
    "BootResin": ((.056, .019, .021), .36, .18),
    "WheelPhenolic": ((.032, .033, .034), .024, .286),
    "GuideInset": ((.073, .062, .048), .145, .61),
    "RimPlate": ((.392, .283, .072), .35, .50),
    "GuidePatina": ((.179, .145, .093), .34, .53),
    "MicMesh": ((.135, .119, .091), .38, .57),
    "MicRib": ((.057, .062, .069), .28, .33),
    "PlateFilm": ((.0054,.00545,.006),.02,.42),
    "RubbedFilm": ((.354,.354,.324),.34,.42),
    "BakeliteOrange": ((.86,.071,.009),0.,.275),
    "ShutoffRed": ((.768,.026,.008),0.,.235),
    "ValveNut": ((.59,.521,.431),.83,.264),
    "TrayEnamel": ((.188,.183,.18),.46,.41),
    "ClipScrews": ((.518, .497, .471), .61, .34),
    "MicSteel": ((.225, .265, .32), .5, .36),
    "WhiteChrome": ((.72, .73, .75), .73, .155),
    "Ferrule": ((.216, .106, .088), .20, .288),
    "TurnedCollar": ((.78, .79, .80), .54, .196),
    "BrightCollar": ((.85, .86, .875), .47, .23),
    "WindowFilm": ((.86, .89, .92), 0., .18, .063),
    "Thread": ((.17, .142, .10), .0, .61),
    "Sleeve": ((.58, .532, .431), .0, .58),
    "Binding": ((.150, .125, .104), 0., .80),
    "ShutPlate": ((.088, .087, .090), .86, .246),
    "ValvePearl": ((.55, .476, .444), .37, .185),
    "Slub": ((.67, .61, .52), 0., .90),
    "Runner": ((.46, .441, .404), .63, .39),
    "FurBinding": ((.255, .219, .186), 0., .88),
    "InlayYarn": ((0.104, 0.075, 0.063), 0.0, 0.90),
    "Sheepskin": ((.539, .482, .419), 0., .92),
    "SeatPile": ((.539, .482, .419), 0., .92),
    "Liner": ((.191, .187, .201), 0.0, 0.63),
    "WindowTaupe": ((0.264, 0.229, 0.215), 0.0, 0.52),
    "Pocket": ((.067, .084, .119), 0.0, 0.328),
    "Quilt": ((0.014, 0.015, 0.019), 0.0, 0.45),
    "Speaker": ((.030, .029, .031), 0.32, 0.62),
    "PedalBlack": ((.025, .027, .028), .188, .329),
    "Scuffed": ((0.042, 0.041, 0.043), 0.28, 0.46),
    "GrilleWire": ((.059, .054, .052), .29, .62),
    "MachinedSteel": ((.78,.78,.76), .69, .265),
    "BrightSteel": ((.72, .714, .706), .63, .162),
    "TurnedNickel": ((.78, .773, .76), .64, .208),
    "SwitchChrome": ((.83, .81, .77), .54, .245),
    "SwitchBat": ((.695,.658,.574), .82, .218),
    "TurnedSteel": ((.608,.59,.565), .77, .241),
    "NutBrass": ((.528,.421,.212), .61, .326),
    "DarkChrome": ((.285,.272,.244), .81, .265),
    "Witness": ((.72, .69, .607), .02, .4),
    "BreakerCap": ((.041,.042,.049), .04, .28),
    "BrownSteel": ((.092,.056,.049), .67, .245),
    "SheaveMetal": ((.18, .16, .158), .30, .61),
    "ForkSteel": ((.121, .117, .12), .16, .54),
    "HoseCloth": ((.081, .069, .069), .06, .59),
    "HoseSpiral": ((.246, .146, .091), .13, .43),
    "KickSatin": ((.494, .45, .421), 0., .43),
    "HelixWire": ((.63, .567, .50), .19, .335),
    "DrawnMetal": ((.67,.662,.642), .74, .237),
    "Spiral": ((.021,.023,.029), .12, .24),
    "CoilVinyl": ((.034, .035, .041), .052, .264),
    "LoomInsulation": ((.525, .521, .50), .015, .54),
    "FlexNickel": ((.281,.278,.276), .25, .391),
    "FramePaint": ((.059, .061, .070), .12, .32),
    "BluedSteel": ((0.050, 0.048, 0.055), 0.83, 0.18),
    "Alloy": ((0.306, 0.322, 0.354), 0.51, 0.39),
    "Washer": ((0.201, 0.212, 0.228), 0.0, 0.43, 0.82),
    "Webbing": ((0.016, 0.015, 0.017), 0.0, 0.87),
    "StrapWarp": ((0.372, 0.348, 0.324), 0.0, 0.80),
    "Strap": ((0.241, 0.211, 0.192), 0.0, 0.80),
    "Radio": ((0.125, 0.131, 0.139), 0.06, 0.45),
    "Panel": ((.166, .17, .187), .105, .407),
    "InstrumentInsert": ((0.150, 0.156, 0.156), 0.06, 0.68),
    "Retainer": ((0.094, 0.090, 0.088), 0.62, 0.33),
    "HorizonSky": ((0.072, 0.420, 0.820), 0.0, 0.58),
    "HorizonEarth": ((0.491, 0.203, 0.062), 0.0, 0.60),
    "Placard": ((0.663, 0.632, 0.522), 0.0, 0.62),
    "Shroud": ((0.036, 0.039, 0.046), 0.0, 0.75),
    "HardRubber": ((.016, .017, .019), 0.0, 0.67),
    "Yoke": ((0.027, 0.030, 0.036), 0.0, 0.36),
    "Charcoal": ((0.055, 0.057, 0.061), 0.09, 0.46),
    "Brushed": ((0.76, 0.77, 0.78), 0.60, 0.40),
    "Fasteners": ((0.35, 0.347, 0.332), 0.37, 0.42),
    "Selector": ((0.735, 0.702, 0.616), 0.0, 0.43),
    "Red": ((0.73, 0.027, 0.015), 0.0, 0.37),
    "GaugeInk": ((0.73, 0.027, 0.015), 0.0, 0.37),
    "FuelCapRed": ((0.56, 0.022, 0.018), 0.04, 0.22),
    "DarkLCD": ((.0041, .0063, .0092), .17, .128),
    "BlackGlass": ((.027, .042, .056), .12, .082, .12),
    "PedestalInk": ((.079, .080, .083), .04, .46),
    "SelectorInk": ((.042, .0415, .041), .28, .45),
    "FasciaInk": ((.088, .089, .090), .04, .4895),
    "BandInk": ((.80, .76, .66), 0., .39),
    "GateInk": ((.036, .037, .050), .28, .45),
    "GateMetal": ((.040, .042, .048), .31, .333),
    "Tarnish": ((.358, .216, .135), .33, .4),
    "Crackle": ((.037, .038, .040), 0.04, 0.46),
    "Vinyl": ((0.034, 0.037, 0.046), 0.0, .423),
    "RollHide": ((.094, .096, .099), .015, .355),
    "AnodizedTab": ((.403, .387, .113), .285, .423),
    "Disconnect": ((.822, .028, .055), .018, .342),
    "TrimKnob": ((.041, .036, .044), .062, .316),
    "HubLeather": ((.042, .044, .051), .018, .288),
    "SocketSteel": ((.259, .251, .241), .46, .408),
    "WheelEnamel": ((.0042, .0046, .0058), .022, .213),
    "SwitchHead": ((.025, .025, .026), .045, .245),
    "CastSleeve": ((.76, .77, .79), .55, .215),
    "RimNickel": ((.74, .735, .71), .84, .17),
    "BlackGloss": ((.014, .016, .021), 0.0, 0.21),
    "Carrier": ((0.38, 0.435, 0.52), 0.18, 0.40),
    "Nylon": ((0.52, 0.54, 0.56), 0.0, 0.35),
    "Ivory": ((0.80, 0.76, 0.66), 0.0, 0.39),
    "Orange": ((0.90, 0.116, 0.024), 0.0, 0.37),
    "ScaleBlue": ((0.33, 0.60, 0.82), 0.0, 0.4),
    "Blue": ((0.017, 0.25, 0.61), 0.0, 0.33),
    "Yellow": ((0.73, 0.62, 0.09), 0.17, 0.36),
    "CompassBrown": ((0.072, 0.046, 0.039), 0.0, 0.44),
    "LockRod": ((.31, .185, .104), .66, .38),
    "Bone": ((.64, .584, .49), .02, .365),
    "Cup": ((.252, .259, .277), .03, .47),
    "ScrewSteel": ((.66, .653, .622), .31, .32),
    "SillAlloy": ((.56, .512, .46), .17, .45),
    "SteelNut": ((.247, .229, .219), .68, .405),
    "Diffuser": ((.89, .817, .54), .0, .34),
    "LampStrip": ((0.32, 0.365, 0.425), 0.11, 0.37),
    "DisplayOff": ((0.009, 0.018, 0.026), 0.04, 0.19),
    "GlazingRubber": ((0.093, 0.082, 0.078), 0.0, 0.41),
    "DoorSeal": ((0.083, 0.095, 0.105), 0.0, 0.61),
    "Seam": ((0.31, 0.316, 0.325), 0.0, 0.61),
    "Rib": ((0.615, 0.628, 0.638), 0.0, 0.39),
    "Tread": ((0.024, 0.025, 0.027), 0.0, 0.86),
    "Sidewall": ((0.034, 0.036, 0.040), 0.0, 0.60),
    "Forging": ((0.58, 0.59, 0.61), 0.82, 0.30),
    "Oxide": ((.163, .113, .087), .44, .46),
    "AnodizedBlack": ((0.036, 0.037, 0.050), 0.28, 0.45),
    # Dull nickel plate on handled parts has a substantial diffuse return in 0407/08.
    "PolishedRod": ((.91, .91, .92), .57, .15),
    "SatinNickel": ((.645, .622, .582), .31, .39),
    "Chrome": ((0.84, 0.86, 0.88), 0.96, 0.10),
    "Brass": ((0.68, 0.53, 0.25), 0.88, 0.26),
    "AlertGreen": ((.105, .222, .038), .1, .17),
    "AmberJewel": ((0.22, 0.11, 0.012), 0.12, 0.10),
    "RedJewel": ((0.18, 0.015, 0.012), 0.12, 0.10),
    "WhiteJewel": ((0.55, 0.54, 0.50), 0.08, 0.14),
    # Translucent finishes: (diffuse_rgb, metallic, roughness, opacity).
    "CoverGlass": ((0.86, 0.90, 0.92), 0.0, 0.04, 0.085),
    "VisorRail": ((0.092, 0.058, 0.073), 0.46, 0.28),
    "VisorBevel": ((.025, .033, .034), .06, .18),
    "VisorTint": ((0.0015, 0.0035, 0.0030), 0.0, 0.10, 0.95),
    # The lenses of the avionics' lamps as they are when dark.
    "KeyLens": ((0.078, 0.080, 0.086), 0.0, 0.42),
    "BlueLens": ((0.017, 0.25, 0.61), 0.0, 0.33),
    "AmberLens": ((0.90, 0.116, 0.024), 0.0, 0.37),
    "WhiteLens": ((0.80, 0.76, 0.66), 0.0, 0.39),
}

# What the same lenses give off with the lamp behind them at full brightness, assumed.
LAMP_GLOW = {
    "KeyLens": (1.0, 1.0, 1.0),
    "BlueLens": (0.0, 0.13, 0.9),
    "AmberLens": (0.95, 0.22, 0.0),
    "WhiteLens": (1.0, 0.96, 0.86),
}


def unit(v):
    return v / np.linalg.norm(v, axis=-1, keepdims=True)


def frame(axis):
    """The first two vectors' cross product is the axis."""
    n = unit(np.asarray(axis))
    a = unit(np.cross(n, X if abs(n[0]) < 0.91 else Y))
    return a, np.cross(n, a), n


def circle(n):
    t = np.arange(n) * (2 * np.pi / n)
    return np.cos(t), np.sin(t)


def catmull_rom(knots, samples_per_seg=8, alpha=0.5, closed=False):
    """Centripetal Catmull-Rom spline (alpha=0.5) avoiding overshoot on uneven knots."""
    pts = np.asarray(knots, dtype=float)
    m = len(pts)
    if m < 2:
        return pts.copy()
    if closed:
        ext = np.vstack((pts[-1:], pts, pts[:2]))
        seg_count = m
    else:
        ext = np.vstack((2.0 * pts[0] - pts[1], pts, 2.0 * pts[-1] - pts[-2]))
        seg_count = m - 1
    out = []
    for i in range(seg_count):
        p0, p1, p2, p3 = ext[i], ext[i + 1], ext[i + 2], ext[i + 3]
        t0 = 0.0
        t1 = t0 + max(float(np.linalg.norm(p1 - p0)), 1e-9) ** alpha
        t2 = t1 + max(float(np.linalg.norm(p2 - p1)), 1e-9) ** alpha
        t3 = t2 + max(float(np.linalg.norm(p3 - p2)), 1e-9) ** alpha
        t = np.linspace(t1, t2, samples_per_seg, endpoint=False)[:, None]
        a1 = (t1 - t) / (t1 - t0) * p0 + (t - t0) / (t1 - t0) * p1
        a2 = (t2 - t) / (t2 - t1) * p1 + (t - t1) / (t2 - t1) * p2
        a3 = (t3 - t) / (t3 - t2) * p2 + (t - t2) / (t3 - t2) * p3
        b1 = (t2 - t) / (t2 - t0) * a1 + (t - t0) / (t2 - t0) * a2
        b2 = (t3 - t) / (t3 - t1) * a2 + (t - t1) / (t3 - t1) * a3
        c = (t2 - t) / (t2 - t1) * b1 + (t - t1) / (t2 - t1) * b2
        out.append(c)
    if not closed:
        out.append(pts[-1:])
    return np.vstack(out)


def resample_polyline(points, count):
    """Arc-length-uniform resampling of an open polyline to `count` points."""
    pts = np.asarray(points, dtype=float)
    seg = np.linalg.norm(np.diff(pts, axis=0), axis=1)
    s = np.concatenate(([0.0], np.cumsum(seg)))
    targets = np.linspace(0.0, s[-1], count)
    return np.stack([np.interp(targets, s, pts[:, k]) for k in range(pts.shape[1])], axis=1)


def smooth_curve(knots, count, samples_per_seg=12, alpha=0.5):
    """Centripetal Catmull-Rom curve resampled to `count` uniform arc-length points."""
    return resample_polyline(catmull_rom(knots, samples_per_seg, alpha, closed=False), count)


def retaining_screw(part, p, normal=-Y, radius=0.0032, *, seated=False, head="Fasteners"):
    """Bevelled pan-head retaining screw with grommet collar and recessed cross slot."""
    n = unit(np.asarray(normal, dtype=float))
    p = np.asarray(p, dtype=float)
    part("Charcoal", "Grommets/Washer").revolve(
        p,
        n,
        [(-0.008, radius * 1.12), (0.0005, radius * 1.18), (0.0014, radius * 1.05)],
        12 if seated else 16, seated=seated,
    )
    cap = part(head, None if head == "Fasteners" else head + "/Fasteners")
    cap.revolve(
        p,
        n,
        [
            (0.0012, radius * 0.98),
            (0.0018, radius * 0.98),
            (0.0023, radius * 0.85),
            (0.00265, radius * 0.55),
            (0.00275, radius * 0.12),
        ],
        16,
    )
    right = unit(np.cross(Z, n) if abs(n[2]) < 0.9 else np.cross(X, n))
    up = np.cross(n, right)
    angle = (p[0] * 143.0 + p[2] * 87.0) % (np.pi * 0.5)
    end = p + 0.00278 * n
    slot = radius * 0.62
    for axis in (np.cos(angle) * right + np.sin(angle) * up, np.cos(angle) * up - np.sin(angle) * right):
        part("HardRubber", "DriveRecess/Fasteners").bar(end - slot * axis, end + slot * axis, radius * 0.145, 5)


def fluted_grip(mesh, center, axis, radius, length, teeth):
    """Straight cut grip with a rounded shoulder and a flat cap (0412)."""
    u, v, w = frame(axis)
    c, s = circle(3 * teeth)
    radial = np.outer(c, u) + np.outer(s, v)
    inset = np.tile([.00035, 0., 0.], teeth)[:, None]
    mesh.loft([center + d * w + radial * (r - scale * inset)
               for d, r, scale in [(0., radius - .00045, 0.), (.00045, radius, 1.),
                                   (length - .00065, radius, 1.), (length, radius - .00055, 0.)]])


def knurl_grip(mesh, center, axis, radius, length, teeth=22, rows=4, depth=0.00042):
    """Faceted diamond-knurled cylindrical barrel with flat end caps."""
    u, v, w = frame(axis)
    center = np.asarray(center, dtype=float)
    nodes = 2 * teeth
    last = 2 * rows
    half = length / last
    angles = np.arange(nodes) * (2 * np.pi / nodes)
    radial = np.outer(np.cos(angles), u) + np.outer(np.sin(angles), v)
    pts = []
    faces = []
    normals = []

    def node(i, j):
        ii = i % nodes
        crest = ((ii + j) % 2 == 0) and (0 < j < last)
        r = radius + (depth if crest else 0.0)
        return center + radial[ii] * r + w * (half * j)

    def add_tri(a, b, c, out_hint):
        n = np.cross(b - a, c - a)
        norm = float(np.linalg.norm(n))
        if norm < 1e-12:
            return
        n /= norm
        if np.dot(n, out_hint) < 0.0:
            b, c = c, b
            n = -n
        base = len(pts)
        pts.extend((a, b, c))
        faces.append((base, base + 1, base + 2))
        normals.extend((n, n, n))

    for i in range(nodes):
        out_dir = radial[i]
        for j in range(last + 1):
            if (i + j) % 2 != 0:
                continue
            l_pt, t_pt, r_pt = node(i - 1, j), node(i, j), node(i + 1, j)
            if j > 0:
                p_pt = node(i, j - 1)
                add_tri(l_pt, p_pt, t_pt, out_dir)
                add_tri(t_pt, p_pt, r_pt, out_dir)
            if j < last:
                q_pt = node(i, j + 1)
                add_tri(l_pt, t_pt, q_pt, out_dir)
                add_tri(t_pt, r_pt, q_pt, out_dir)
    mesh.add(pts, faces, normals)
    start_ring = np.array([node(i, 0) for i in range(nodes)])
    end_ring = np.array([node(i, last) for i in range(nodes)])
    mesh.cap(start_ring[::-1])
    mesh.cap(end_ring)


def rounded(width, height, radius, segments):
    """Counter-clockwise rounded rectangle."""
    w, h = width * 0.5, height * 0.5
    if radius <= 0:
        return np.array([(w, h), (-w, h), (-w, -h), (w, -h)])
    r = min(radius, w * 0.99, h * 0.99)
    arcs = []
    for i, (sx, sy) in enumerate(((1, 1), (-1, 1), (-1, -1), (1, -1))):
        t = (i + np.linspace(0, 1, segments + 1)) * (np.pi / 2)
        arcs.append(np.stack((sx * (w - r) + r * np.cos(t), sy * (h - r) + r * np.sin(t)), 1))
    return np.vstack(arcs)


def window_frame(mesh, centre, width, height, radius, window, offset, depth, bevel, x=0, lip_left=0.,
                 splay=0.):
    """Rolled outside edge and splayed inner lip, with flat front and rear lands."""
    def ring(w, h, r, projection, shift=0, land=0.):
        u, v = rounded(w, h, r, 6).T
        # Extra roll at the left cheek of the lower radio stack.
        cheek = land * np.clip(-u / (w*.47),0.,1.)
        return (centre + np.outer(.45*cheek - projection,Y) + np.outer(u-.54*land,X)
                + np.outer(v+shift+.40*land,Z))

    outer = [ring(width, height, radius, 0, land=lip_left)]
    for angle in np.linspace(0, np.pi / 2, 6):
        s = bevel * (1 - np.cos(angle))
        p = depth - bevel * (1 - np.sin(angle))
        outer.append(ring(width - 2 * s, height - 2 * s, radius - s, p, land=lip_left))
    w, h = window
    r = min(0.003, h * 0.3)
    lip = ((bevel, depth), (0.25 * bevel, depth - 0.5 * bevel), (0, depth - bevel), (0, 0))
    inner = [x * X + ring(w + 2 * d, h + 2 * d, r + d, y, offset) for d, y in lip]
    # The navigator has a broad chamfer beside the screen and a narrow
    # ledge above and below. The glazing lands remain at the aperture.
    if splay:
        for row, weight in zip(inner[:2], (1., .38)):
            row[:, 0] += np.sign(row[:, 0]) * splay * weight
    mesh.loft(outer, caps=False)
    mesh.loft([outer[-1], inner[0]], caps=False)
    mesh.loft(inner, caps=False)
    mesh.loft([inner[-1], outer[0]], caps=False)


def weighted_normals(points, faces):
    """Weight face normals by corner angle, independent of diagonal splits."""
    normals = np.zeros_like(points)
    triangle = points[faces]
    for k in range(3):
        edge = triangle[:, (k + 1) % 3] - triangle[:, k]
        other = triangle[:, (k + 2) % 3] - triangle[:, k]
        cross = np.cross(edge, other)
        angle = np.arctan2(np.linalg.norm(cross, axis=1), (edge * other).sum(axis=1))
        np.add.at(normals, faces[:, k], unit(cross) * angle[:, None])
    return unit(normals)


def triangles(a, b, c, d):
    return np.vstack((np.stack((a, b, c), -1), np.stack((a, c, d), -1))).reshape(-1, 3)


def join_rim(count):
    """Triangulate a convex end by alternating ears from opposite sides."""
    k = np.arange(count-2)
    left = (k+1)//2
    right = count-1-k//2
    mid = np.where(k % 2, right-1, left+1)
    return np.column_stack((left, mid, right))


class Mesh:
    """Buffers for a single USD prim. Angles are in radians."""

    def __init__(self):
        self.points = []
        self.faces = []
        self.normals = []
        self.count = 0
        self.wear = []

    def add(self, points, faces, normals=None):
        points = np.array(points, dtype=float).reshape(-1, 3)
        faces = np.array(faces, dtype=int).reshape(-1, 3)
        self.points.append(points)
        self.faces.append(faces + self.count)
        if normals is None:
            normals = weighted_normals(points, faces)
        if not np.isfinite(normals).all():
            raise ValueError("folded or degenerate triangle")
        self.normals.append(normals)
        self.count += len(points)

    def loft(self, loops, closed=False, caps=True, *, buried=None):
        """Join equal sections. Loops wind counter-clockwise looking down the axis."""
        if buried is not None and (buried not in (0, -1) or closed or not caps):
            raise ValueError("A buried rim must be an end of a capped loft")
        loops = np.array(loops)
        count, n, _ = loops.shape
        rings = np.arange(count * n).reshape(count, n)
        pair = np.roll(rings, -1, axis=1)
        end = None if closed else -1
        a, b = rings[:end], pair[:end]
        c, d = np.roll(pair, -1, axis=0)[:end], np.roll(rings, -1, axis=0)[:end]
        faces = triangles(a, b, c, d)
        if caps or closed:
            # Sum oriented tetrahedra. Mixed winding can produce a black
            # recess in an otherwise watertight piece after the AO bake.
            xyz = loops - loops[0].mean(axis=0)
            v0, v1, v2 = xyz.reshape(-1, 3)[faces].transpose(1, 0, 2)
            volume = np.sum(v0 * np.cross(v1, v2))
            if not closed:
                # Fan at the first section is coplanar with the origin.
                tip = xyz[-1]
                volume += np.sum(tip.mean(axis=0) * np.cross(tip, np.roll(tip, -1, axis=0)))
            if volume <= 0:
                raise ValueError("inward or flat loft")
        if buried is not None:
            # Share the rim with the hidden cap inside the supporting solid.
            # Retain the hard split around the opposite, exposed face.
            rim = rings[buried]
            if buried == 0:
                rim = rim[::-1]
            fan = np.column_stack((np.full(n, loops.size//3), rim, np.roll(rim, -1)))
            self.add(np.vstack((loops.reshape(-1, 3), loops[buried].mean(axis=0))),
                     np.vstack((faces, fan)))
        else:
            self.add(loops, faces)
        if caps and not closed:
            if buried != 0:
                self.cap(loops[0, ::-1])
            if buried != -1:
                self.cap(loops[-1])

    def brow(self, loops, *, hard_sides=False, parallel_back=False):
        """Bridge paired edges along the ends of an arched band, avoiding fan overlaps."""
        n = len(loops[0])
        if hard_sides:
            # Separate the narrow returns from the sloping deck and underside.
            # At a steep shoulder they can meet almost back to back.
            for start, stop in ((0, n // 2 - 1), (n // 2 - 1, n // 2), (n // 2, n - 1), (n - 1, n)):
                strip = np.asarray(loops)[:, np.arange(start, stop + 1) % n]
                ids = np.arange(strip.shape[0] * strip.shape[1]).reshape(strip.shape[:2])
                # For a thin folded sheet the back follows the same diagonal
                # as the face. Opposed diagonals can cross on warped quads.
                back = parallel_back and start == n // 2
                if back:
                    ids = ids[:, ::-1]
                faces = triangles(ids[:-1, :-1], ids[:-1, 1:], ids[1:, 1:], ids[1:, :-1])
                self.add(strip, faces[:, ::-1] if back else faces)
        else:
            self.loft(loops, caps=False)
        left = np.arange(n // 2 - 1)
        right = n - left - 1
        faces = triangles(left, left + 1, right - 1, right)
        self.add(loops[0], faces[:, ::-1])
        self.add(loops[-1], faces)

    def cap(self, ring):
        """A flat end face, split at the perimeter to retain a crisp edge."""
        n = len(ring)
        indexes = np.arange(n)
        self.add(
            np.vstack((ring, ring.mean(axis=0))),
            np.stack((np.full(n, n), indexes, (indexes + 1) % n), axis=1),
        )

    def box(self, center, size, radius=0.0, segments=2, axes=(X, Y, Z), bevel=0.0, *, seated=False):
        """Rounded in the first / third axes with an optional rolled front and back lip."""
        x, y, z = axes
        w, d, h = size
        b = min(bevel, d * 0.49, w * 0.3, h * 0.3, radius * 0.95)
        layers = [(-d / 2, b), (d / 2, b)]
        if b > 0:
            layers[1:1] = [(-d / 2 + b, 0), (d / 2 - b, 0)]

        def ring(depth, inset):
            u, v = rounded(w - 2 * inset, h - 2 * inset, radius - inset, segments).T
            return center + depth * y + np.outer(u, x) - np.outer(v, z)

        loops = [ring(*layer) for layer in layers]
        if radius == 0:
            for i in range(4):
                self.cap(
                    np.array([loops[j][(i + k) % 4] for j, k in ((0, 0), (0, 1), (1, 1), (1, 0))])
                )
            self.cap(loops[0][::-1])
            self.cap(loops[-1])
        else:
            self.loft(loops, buried=-1 if seated else None)

    def revolve(self, center, axis, profile, n=24, closed=False, *, seated=False):
        """A lathed solid or annulus from ordered (axial, radial) pairs."""
        u, v, w = frame(axis)
        c, s = circle(n)
        rim = np.outer(c, u) + np.outer(s, v)
        self.loft([center + w * offset + rim * radius for offset, radius in profile], closed,
                  buried=0 if seated else None)

    def bar(self, start, end, radius, n=12, tip=None):
        delta = np.subtract(end, start)
        self.revolve(start, delta, [(0, radius), (np.linalg.norm(delta), tip or radius)], n)

    def sweep(self, path, radius, guide, n=8, closed=False, section=None):
        """Sweep a tube with a fixed reference normal along an open or closed path."""
        points = np.array(path)
        tangent = np.roll(points, -1, axis=0) - np.roll(points, 1, axis=0)
        if not closed:
            tangent[0] = points[1] - points[0]
            tangent[-1] = points[-1] - points[-2]
        v = unit(np.cross(tangent, guide))
        u = unit(np.cross(v, tangent))
        rect = np.array(section) if section is not None else np.stack(circle(n), 1)
        r = np.broadcast_to(radius, (len(points),))
        self.loft(
            [
                point + scale * (np.outer(rect[:, 0], a) + np.outer(rect[:, 1], b))
                for point, scale, a, b in zip(points, r, u, v)
            ],
            closed,
        )

    def dial(self, center, radius):
        """A round printed face leaves the panel visible at the case corners."""
        c, s = circle(64)
        rim = center + radius * (np.outer(c, X) + np.outer(s, Z))
        self.cap(rim)
        return np.vstack((rim, center))

    def disc(self, center, radius, normal=-Y, n=64):
        """Flat circular disc facing `normal` (e.g. instrument cover crystal)."""
        u, v, _ = frame(normal)
        c, s = circle(n)
        rim = np.asarray(center, dtype=float) + radius * (np.outer(c, u) + np.outer(s, v))
        self.cap(rim)
        return rim

    def insert(self, center, radius, perimeter):
        """Fascia pierced for a horizon drum. Keep the outer bevel off its printed scale."""
        # Add stations on long edges so the circular aperture stays round.
        rim = []
        for a, b in zip(perimeter, np.roll(perimeter, -1, axis=0)):
            steps = max(1, int(np.ceil(np.linalg.norm(a - b) / 0.004)))
            rim.extend(np.linspace(a, b, steps, endpoint=False))
        outer = np.array(rim[::-1])
        direction = outer - center
        inner = center + direction * radius / np.linalg.norm(direction, axis=1, keepdims=True)
        # Split the face at its edges for a flat normal. Averaging the
        # cylindrical bore into the face produces radial shading streaks.
        self.loft([inner, outer], caps=False)
        self.loft([outer, outer + 0.008 * Y, inner + 0.008 * Y, inner], caps=False)

    def plate(self, center, width, height):
        """A face in the pilot's XZ plane, normal pointing aft."""
        self.add(
            [
                center + x * width / 2 * X + z * height / 2 * Z
                for x, z in ((-1, -1), (1, -1), (1, 1), (-1, 1))
            ],
            [(0, 1, 2), (0, 2, 3)],
        )

    def annulus(self, center, inner, outer, n=64):
        """An aft-facing circular aperture in the XZ plane."""
        c, s = circle(n)
        ring = np.outer(c, X) + np.outer(s, Z)
        points = np.vstack((center + ring * inner, center + ring * outer))
        k = np.arange(n)
        nxt = (k + 1) % n
        self.add(points, triangles(k, k + n, nxt + n, nxt))
        return points

    def flat_ends(self):
        """Remove centres only on separate, planar, convex end fans.

        Do this at export. Layout and stamping still see the unedited sections.
        Test the triangles in delivery precision. Keep the original split at
        every hard edge and retain centre points on all formed surfaces.
        """
        kept = np.ones(self.count, dtype=bool)
        offset = 0
        batches = []
        for p, n, f in zip(self.points, self.normals, self.faces, strict=True):
            size = len(p)-1
            centre = offset + size
            # Retain a central irradiance sample on broad faces such
            # as the opaque card carrier and fuel selector. Limit the
            # span to two smoothing lengths in the Skyhawk light bake.
            if (size >= 4 and len(f) == size and np.all(f[:, 0] == centre)
                    and np.max(np.linalg.norm(p[:-1]-p[-1], axis=1)) < .019
                    and np.array_equal(f[:, 1], offset+np.arange(size))
                    and np.array_equal(f[:, 2], np.roll(f[:, 1], -1))
                    and np.max(np.abs(n - n[-1])) < 1.e-8):
                new = join_rim(size)
                rim = p[:-1].astype(np.float32)
                edge = np.roll(rim, -1, 0)-rim
                turns = np.cross(edge, np.roll(edge, -1, 0)) @ n[-1]
                a, b, c = rim[new].transpose(1, 0, 2)
                area = np.cross(b-a, c-a) @ n[-1]
                if (np.min(turns) > 1.e-10 and np.min(area) > 5.e-10
                        and np.ptp(p @ n[-1]) < 1.e-10):
                    f = new+offset
                    kept[centre] = False
            batches.append(f)
            offset = centre+1
        faces = np.vstack(batches)
        if offset != self.count or not np.all(kept[faces]):
            raise ValueError("cap centre in use by a neighbouring patch")
        ids = np.cumsum(kept)-1
        return kept, ids[faces]

    def write(self, mesh, crease=False):
        pts = np.vstack(self.points).astype(np.float32)
        faces = np.vstack(self.faces)
        normals = np.vstack(self.normals).astype(np.float32)
        wear = None
        if self.wear:
            # Boot contact and wear are measured on the casting before
            # installation. Duplicate the attributes at every split.
            wear = np.vstack(self.wear).astype(np.float32)
            if wear.shape != (len(pts), 2) or not np.all((wear >= 0) & (wear <= 1)):
                raise ValueError(f"{mesh.GetPath()}: invalid wear field")
        # The two coiled cables retain full rings and their end centres
        # for the independent section-to-section clearance check.
        if (crease and wear is None and str(mesh.GetPath()).startswith("/C172/Cabin/")
                and mesh.GetPrim().GetName() not in ("MicCable", "PilotSpiral")):
            keep, faces = self.flat_ends()
            pts, normals = pts[keep], normals[keep]
        if crease:
            # At a tight return the material turns through more than a
            # right angle. Give the back of the fold its own normal, with
            # the exact same position so the welded seam stays closed.
            a, b, c = pts[faces].transpose(1, 0, 2)
            face = unit(np.cross(b-a, c-a))
            i, j = np.nonzero(np.einsum("ik,ijk->ij",face,normals[faces]) <= .01)
            if len(i):
                extra = pts[faces[i,j]]
                if wear is not None:
                    wear = np.vstack((wear, wear[faces[i,j]]))
                faces[i,j] = len(pts) + np.arange(len(i))
                pts = np.vstack((pts, extra))
                normals = np.vstack((normals, face[i])).astype(np.float32)
        if crease and '/InstrumentPanel/Fascia/' in str(mesh.GetPath()):
            # Pierced panel courses can share endpoints. Preserve the
            # first occurrence and every difference in shading normal.
            # Neither a hard edge nor a display UV is a welding seam.
            _, keep, inverse = np.unique(np.c_[pts, normals], axis=0,
                                         return_index=True, return_inverse=True)
            order = np.argsort(keep)
            pts, normals = pts[keep[order]], normals[keep[order]]
            faces = np.argsort(order)[inverse.ravel()[faces]]
        if wear is not None:
            if len(pts) != len(wear):
                raise ValueError("weld would remove wear vertices")
            uv = UsdGeom.PrimvarsAPI(mesh).CreatePrimvar(
                "st", Sdf.ValueTypeNames.TexCoord2fArray, "vertex")
            uv.Set(Vt.Vec2fArray.FromNumpy(wear))
        mesh.CreatePointsAttr(Vt.Vec3fArray.FromNumpy(pts))
        mesh.CreateNormalsAttr(Vt.Vec3fArray.FromNumpy(normals))
        mesh.SetNormalsInterpolation("vertex")
        mesh.CreateFaceVertexCountsAttr(Vt.IntArray(len(faces), 3))
        mesh.CreateFaceVertexIndicesAttr(Vt.IntArray.FromNumpy(faces.astype(np.int32).ravel()))
        mesh.CreateExtentAttr(
            [Gf.Vec3f(*pts.min(axis=0).tolist()), Gf.Vec3f(*pts.max(axis=0).tolist())]
        )
        mesh.CreateSubdivisionSchemeAttr("none")


# White-relative medians from low-contrast patches in at least two views.
# Key by finish and component so e.g. the seat and headrest hides can
# have different dyes without changing grain, gloss, or the batched mesh.
CABIN_COLOURS = {
    ("SatinNickel", "Toggle"): (.461, .45, .429),
    ("SatinNickel", "Collars"): (.901, .877, .841),
    ("SatinNickel", "KnobCaps"): (.713, .704, .691),
    ("SatinNickel", "RadioDimmer"): (.713, .704, .691),
    ("SatinNickel", "StaticButton"): (.728, .735, .74),
    ("Runner", "Rails"): (.69, .695, .708),
    ("Runner", "RailHead"): (.82, .823, .834),
    ("Scuffed", "TrackGroove"): (.30, .313, .332),
    ("Scuffed", "TrackHoles"): (.037, .04, .045),
    ("Binding", "RailWelt"): (.102, .101, .104),
    ("Binding", "Welt"): (.108, .107, .109),
    ("FuelCapRed", "Bottle"): (.617, .031, .022),
    ("FuelCapRed", "Cradle"): (.231, .022, .018),
    ("Fasteners", "Fasteners"): (.45, .441, .421),
    ("AnodizedBlack", "SelectorPlate"): (.042, .0415, .041),
    ("Runner", "TrackLip"): (.77, .779, .785),
    ("Runner", "Runner"): (.69, .695, .708),
    ("SatinNickel", "Discharge"): (.84, .853, .867),
    ("Scuffed", "MatLip"): (.172, .158, .149),
    ("Scuffed", "HeelMats"): (.132, .132, .142),
    ("Scuffed", "MatRibs"): (.146, .144, .150),
    ("Scuffed", "ToeBoard"): (.16, .148, .127),
    ("BlackGloss", "Microphone"): (.018, .021, .027),
    ("Crackle", "Crackle"): (.088, .089, .090),
    ("Crackle", "LeftReturn"): (.061, .062, .064),
    ("Crackle", "RightReturn"): (.061, .062, .064),
    ("Crackle", "Pedestal"): (.058, .057, .056),
    ("GuidePatina", "Carriage"): (.068, .051, .034),
    ("Crackle", "SwitchStrip"): (.0775, .0765, .0755),
    ("WindowTaupe", "WindowRubber"): (.402, .377, .359),
    ("WindowTaupe", "QuarterTrim"): (.389, .364, .339),
    ("WindowTaupe", "BacklightTrim"): (.389, .364, .339),
    ("WindowTaupe", "ArmShelf"): (.303, .291, .278),
    ("DoorTrim", "DoorCards"): (.337, .321, .305),
    ("DoorTrim", "WindowLedge"): (.244, .236, .224),
    ("DoorTrim", "DoorTrim"): (.332, .334, .344),
    ("Pocket", "SlipPockets"): (.085, .103, .123),
    ("Pocket", "SlipSeams"): (.076, .102, .142),
    ("Pocket", "MapPockets"): (.188, .190, .213),
    ("Pocket", "Piping"): (.214, .257, .324),
    ("PedalBlack", "WornEdges"): (.062, .055, .052),
    ("KickSatin", "KickWall"): (.359, .337, .328),
    ("DoorTrim", "KickWall"): (.398, .390, .397),
    ("Pocket", "KickPlate"): (.065, .091, .133),
    ("Quilt", "Firewall"): (.054, .054, .060),
    ("Insulation", "FoamEdge"): (.854, .581, .236),
    ("Insulation", "ChafePlate"): (.742, .748, .762),
    ("Retainer", "HeelCheeks"): (.019, .020, .023),
    ("Retainer", "FireSheave"): (.278, .206, .195),
    ("DoorTrim", "FireLiner"): (.825, .805, .741),
    ("PedalBlack", "Pads"): (.031, .032, .034),
    ("PedalBlack", "Heel"): (.034, .035, .037),
    ("PedalBlack", "Charcoal"): (.038, .038, .039),
    ("PedalBlack", "HeelRibs"): (.048, .047, .048),
    **{("PaintedIvory", name): (.965, .963, .96) for name in
       ("ServiceLabel", "ServiceLine0", "ServiceLine1", "ServiceLine2", "ServiceLine3")},
    ("Crackle", "Lid"): (.064, .065, .068),
    ("Crackle", "BoxRebate"): (.057, .055, .056),
    ("DoorTrim", "Glovebox"): (.584, .482, .358),
    # The black carrier is the same 14/255 sRGB as the dial atlas background.
    ("HardRubber", "Breakers/LabelStrips"): (.00439, .00439, .00439),
    ("HardRubber", "Trim/HardRubber"): (.008, .010, .011),
    ("HardRubber", "Lining/HardRubber"): (.010, .010, .009),
    ("Leather", "Headrests"): (.466, .428, .425),
    ("Leather", "Leather"): (.714, .642, .625),
    ("Liner", "Console"): (.202, .202, .228),
    ("Liner", "Liner"): (.148, .149, .151),
}


# One roughness per crackle substrate. The carrier, switch strip and
# soft lower lip share the grain recipe but have different finishes.
CABIN_ROUGHNESS = {
    ("PedalBlack", "Pads"): .31,
    ("SatinNickel", "Toggle"): .321,
    ("SatinNickel", "KnobCaps"): .206,
    ("SatinNickel", "RadioDimmer"): .206,
    ("SatinNickel", "StaticButton"): .28,
    ("Runner", "Rails"): .345,
    ("Runner", "TrackLip"): .33,
    ("SatinNickel", "Discharge"): .305,
    ("FuelCapRed", "Bottle"): .315,
    ("Fasteners", "Fasteners"): .255,
    ("Crackle", "Crackle"): .4895,
    ("Crackle", "SwitchStrip"): .4893,
    ("Crackle", "Pedestal"): .51,
    ("GuidePatina", "Carriage"): .613,
}


def finish(stage, name, component=""):
    """Bind an existing finish or create its linear UsdPreviewSurface once."""
    path = "/C172/Materials/Mat" + name
    colour = None
    if "/Cabin/" in component:
        key = component.rsplit("/", 2 if name == "HardRubber" else 1)[1:]
        colour = CABIN_COLOURS.get((name, "/".join(key)))
        if colour is not None:
            path += "_" + "_".join(key)
    if not stage.GetPrimAtPath(path) and name in FINISHES:
        spec = FINISHES[name]
        rgb, metal, rough = spec[:3]
        if colour is not None:
            rough = CABIN_ROUGHNESS.get((name, "/".join(key)), rough)
        opacity = spec[3] if len(spec) > 3 else None
        material = UsdShade.Material.Define(stage, path)
        shader = UsdShade.Shader.Define(stage, path + "/PreviewSurface")
        shader.CreateIdAttr("UsdPreviewSurface")
        inputs = [
            ("diffuseColor", Sdf.ValueTypeNames.Color3f, Gf.Vec3f(*(colour or rgb))),
            ("metallic", Sdf.ValueTypeNames.Float, metal),
            ("roughness", Sdf.ValueTypeNames.Float, rough),
        ]
        if opacity is not None:
            inputs.append(("opacity", Sdf.ValueTypeNames.Float, opacity))
        if name in LAMP_GLOW:
            inputs.append(("emissiveColor", Sdf.ValueTypeNames.Color3f, Gf.Vec3f(*LAMP_GLOW[name])))
        for key, ty, value in inputs:
            shader.CreateInput(key, ty).Set(value)
        material.CreateSurfaceOutput().ConnectToSource(shader.ConnectableAPI(), "surface")
    return Sdf.Path(path)


def controls(prim, joints):
    for index, (channel, origin, axis, per_unit, slides) in enumerate(joints):
        for key, ty, value in (
            ("channel", Sdf.ValueTypeNames.Token, channel),
            ("origin", Sdf.ValueTypeNames.Double3, Gf.Vec3d(*origin)),
            ("axis", Sdf.ValueTypeNames.Double3, Gf.Vec3d(*axis)),
            ("perUnit", Sdf.ValueTypeNames.Double, per_unit),
            ("rest", Sdf.ValueTypeNames.Double, switchgear.REST.get(channel, 0.0)),
            ("slides", Sdf.ValueTypeNames.Bool, slides),
        ):
            prim.CreateAttribute(f"sim:control{index}:{key}", ty).Set(value)


class Assembly:
    """Group parts by function, motion and finish instead of issuing a draw per screw."""

    def __init__(self, stage):
        self.stage = stage
        self.meshes = defaultdict(Mesh)
        self.metadata = {}
        self.uvs = {}
        self.instruments = {}
        self.screens = {}
        self.stencils = {}
        self.outlines = {}
        self.origins = {}
        self.needles = {}

    def group(self, path, role="cabin_interior", joints=()):
        def part(material, name=None):
            key = path + "/" + (name or material)
            self.metadata[key] = material, role, joints, None
            return self.meshes[key]

        return part

    def display(self, path, center, width, height, label=None, aperture=0.0):
        self.metadata[path] = "HardRubber", "display_surface", (), label
        if aperture or "/Instruments/" in path:
            shape = self.meshes[path]
            points = (
                shape.annulus(center, aperture, width * 0.5)
                if aperture else shape.dial(center, width * 0.5)
            )
            self.uvs[path] = [
                (float(0.5 + x / width), float(0.5 - z / height)) for x, _, z in points - center
            ]
        else:
            self.meshes[path].plate(center, width, height)

    def write(self):
        for name, source in self.meshes.items():
            material, role, joints, label = self.metadata[name]
            if role == "display_surface" and panel_print.on_paint(name):
                material = "PedestalInk" if name.endswith("/Jack") else "FasciaInk"
                legend = name.rsplit("/", 1)[-1]
                if legend in panel_print.GATE:
                    material = "GateMetal"
                elif legend in panel_print.FUEL:
                    material = "SelectorInk"
            if role == "display_surface" and "/Avionics/" in name and "/Legends/" in name:
                # The narrow legends use the same anodized substrate and
                # ink transfer as the flap gate, including in direct flash.
                material = "GateInk"
            path = "/C172/" + name
            mesh = UsdGeom.Mesh.Define(self.stage, path)
            prim = mesh.GetPrim()
            UsdShade.MaterialBindingAPI.Apply(prim)
            prim.CreateRelationship("material:binding").SetTargets([finish(self.stage, material, path)])
            prim.CreateAttribute("sim:partRole", Sdf.ValueTypeNames.Token).Set(role)
            # Keep sub-millimetre detail in the shadow geometry, without
            # tracing a separate irradiance sample for each facet.
            detail = ("/Knurls", "/Fasteners", "/Washer", "/Weave", "/TrackHoles", "/Band", "/SeatKnurls",
                      "/ModeController/PitchWheel")
            if role in ("cabin_interior", "cockpit_control") and name.endswith(detail):
                prim.CreateAttribute("sim:omitCabinLight", Sdf.ValueTypeNames.Bool).Set(True)
            # The window and bounce trace already supplies shelter
            # for broad interior receivers. Omit their redundant AO
            # samples. These meshes still cast shadows and scatter light.
            if name in (
                "Cabin/Lining/Headliner", "Cabin/Lining/KickWall",
                "Cabin/Lining/Firewall", "Cabin/RearBench/Leather",
            ):
                prim.CreateAttribute("sim:omitOcclusion", Sdf.ValueTypeNames.Bool).Set(True)
            if material in GRAIN_PITCH_M:
                prim.CreateAttribute("sim:grainPitchM", Sdf.ValueTypeNames.Float).Set(
                    GRAIN_PITCH_M[material]
                )
            if material in RELIEF:
                kind, pitch = RELIEF[material]
                owners = RESERVED_PITCHES.get((kind, np.float32(pitch)))
                if owners and material not in owners:
                    raise ValueError(f"{material} uses {kind} pitch reserved for {owners}")
                prim.CreateAttribute("sim:relief", Sdf.ValueTypeNames.Token).Set(kind)
                prim.CreateAttribute("sim:grainPitchM", Sdf.ValueTypeNames.Float).Set(pitch)
            if role == "instrument_needle":
                prim.CreateAttribute("sim:needleChannel", Sdf.ValueTypeNames.Int).Set(self.needles[name])
            if role == "display_surface":
                uv = UsdGeom.PrimvarsAPI(prim).CreatePrimvar(
                    "st", Sdf.ValueTypeNames.TexCoord2fArray, "vertex"
                )
                supports = []
                ink = self.outlines.get(name)
                if ink is None and label:
                    ink = panel_print.edges(name, label, source.points[0], supports)
                full = [(0, 1), (1, 1), (1, 0), (0, 0)]
                if supports:
                    a, b, _, d = source.points[0]
                    source = Mesh()
                    # The atlas measures its aspect from four extremities.
                    # A narrow first character (INST) cannot size a whole line.
                    uv_points = np.vstack(supports)
                    corners = [np.argmin(np.linalg.norm(uv_points-p, axis=1)) for p in full]
                    order = corners + [i for i in range(len(uv_points)) if i not in corners]
                    full = uv_points[order]
                    quads = np.argsort(order).reshape(-1, 4)
                    if name in self.stencils:
                        carrier = self.meshes[self.stencils[name]]
                        projected, faces, full = stencil.wrap(
                            carrier, self.meshes[name].points[0], full, quads, name)
                        source.add(projected, faces)
                    else:
                        source.add([a + u*(b-a) + (1-v)*(d-a) for u,v in full],
                                   triangles(*quads.T))
                uv.Set(full if supports else self.uvs.get(name, full))
                if label:
                    prim.CreateAttribute("sim:placard", Sdf.ValueTypeNames.String).Set(label)
                if ink is not None:
                    if len(ink) > 2*8192 or len(ink) % 2 or not ((ink >= 0) & (ink <= 1)).all():
                        raise ValueError(f"{name} will not render as a vector plate")
                    prim.CreateAttribute("sim:inkEdges", Sdf.ValueTypeNames.Float2Array).Set(
                        Vt.Vec2fArray.FromNumpy(ink)
                    )
                if name in self.screens:
                    # The avionics aboard may light it, with a picture of so many pixels.
                    prim.CreateAttribute("sim:liveScreen", Sdf.ValueTypeNames.Int2).Set(
                        Gf.Vec2i(*self.screens[name])
                    )
                if name in self.instruments:
                    case = self.instruments[name]
                    prim.CreateAttribute("sim:instrumentProfile", Sdf.ValueTypeNames.Token).Set(
                        case["profile"]
                    )
                    if "receiver" in case:
                        prim.CreateAttribute("sim:receiver", Sdf.ValueTypeNames.Token).Set(
                            case["receiver"]
                        )
            if name in self.origins:
                UsdGeom.XformCommonAPI(prim).SetTranslate(Gf.Vec3d(*self.origins[name]))
            controls(prim, joints)
            source.write(mesh, crease=role in ("cabin_interior", "cockpit_control", "panel_lamp"))
            spec = FINISHES.get(material)
            if role == "cabin_glass" or (spec is not None and len(spec) > 3 and spec[3] < 1.0):
                mesh.CreateDoubleSidedAttr(True)

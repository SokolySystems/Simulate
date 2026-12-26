"""Bare wheels, carriers and brake hardware. Local wheel frames are the POH axle centres."""

import numpy as np
from stations import MAIN_RADIUS, NOSE_AXLE, NOSE_RADIUS, main_axle
from surfaces import X, Y, Z, catmull_rom, circle, frame, rounded


def tire(mesh, radius, width, bead):
    """Round shoulders, sidewall and the two shallow circumferential channels."""
    profile = [
        (-0.66, bead),
        (-0.82, bead + 0.006),
        (-0.954, 0.627 * radius),
        (-1, 0.745 * radius),
        (-0.963, 0.845 * radius),
        (-0.826, 0.919 * radius),
        (-0.678, 0.967 * radius),
        (-0.498, 0.989 * radius),
        (-0.349, 0.996 * radius),
        (-0.312, 0.997 * radius),
        (-0.302, 0.997 * radius),
        (-0.294, 0.994 * radius),
        (-0.279, 0.990 * radius),
        (-0.222, 0.990 * radius),
        (-0.213, 0.994 * radius),
        (-0.187, 0.999 * radius),
    ]
    if radius == MAIN_RADIUS:
        # 0430, millimetres from the centre plane and axle. The inner
        # two worn channels have flat bottoms. The narrow outer cuts
        # break into the shoulder, just inside the rubbed casing.
        contour = [(53, 79), (66, 89), (75, 135), (78.2, 166),
                   (75.6, 187), (70, 202), (62, 212.8), (55, 216),
                   (54, 214.6), (52, 214.9), (51, 217.6), (46, 219.1),
                   (25, 221.5), (24, 218.8), (19, 219), (18, 222)]
        profile = [(-.002*x/width, .001*r) for x, r in contour]
    closed = profile + [(0, radius)] + [(-x, r) for x, r in reversed(profile)]
    mesh.revolve(np.zeros(3), X, [(x * width / 2, r) for x, r in closed], 56 if radius == MAIN_RADIUS else 64, True)


def wheel(assembly, name, role, side):
    nose = not side
    group = assembly.group("LandingGear/" + name, role)
    radius, width, bead = (NOSE_RADIUS, 0.127, 0.078) if nose else (MAIN_RADIUS, 0.160, 0.079)
    tire(group("Tread", "Tire"), radius, width, bead)
    # Slightly smoother satin-matte rubber cheek bands on both tire sidewalls (within outer radius).
    if not nose:
        width = .1564
    for facing in (-1, 1):
        sw_profile = [
            (facing * 0.72 * width / 2, bead + 0.004),
            (facing * 0.86 * width / 2, bead + 0.010),
            (facing * 0.968 * width / 2, 0.635 * radius),
            (facing * 1.006 * width / 2, 0.745 * radius),
            (facing * 0.968 * width / 2, 0.840 * radius),
            (facing * 0.895 * width / 2, 0.895 * radius),
            (facing * 0.845 * width / 2, 0.895 * radius),
            (facing * 0.935 * width / 2, 0.745 * radius),
        ]
        if facing > 0:
            sw_profile = list(reversed(sw_profile))
        group("Sidewall", "TireSidewall").revolve(np.zeros(3), X, sw_profile, 32, True)
    half = 0.052 if nose else 0.065
    # An annular hub with its axle bore and dished, turned lip.
    group("Forging", "Hubcap").revolve(
        np.zeros(3),
        X,
        [
            (-half, 0.014),
            (-half, 0.032),
            (-half + 0.004, 0.042),
            (-half + 0.003, bead - 0.006),
            (-half - 0.003, bead - 0.001),
            (-half - 0.003, bead + 0.004),
            (-half, bead + 0.006),
            (half, bead + 0.006),
            (half + 0.003, bead + 0.004),
            (half + 0.003, bead - 0.001),
            (half - 0.003, bead - 0.006),
            (half - 0.004, 0.042),
            (half, 0.032),
            (half, 0.014),
        ],
        36,
        True,
    )
    for facing in (-1, 1) if nose else (side,):
        axis = facing * X
        # Recessed annulus with radial webs between the hub ventilation slots.
        outer = 0.046 if nose else bead - 0.007
        inner = 0.041 if nose else 0.046
        group("Oxide").revolve(
            np.zeros(3),
            axis,
            [
                (half - 0.004, outer),
                (half, outer),
                (half, inner + 0.001),
                (half - 0.003, inner),
                (half - 0.004, inner),
            ],
            36,
            True,
        )
        for a in np.arange(0 if nose else 32) * (2 * np.pi / 32):
            radial = Y * np.cos(a) + Z * np.sin(a)
            a = axis * (half + 0.0006) + radial * inner
            group("Forging").bar(a, a + radial * (outer - inner), 0.002, 5, tip=0.0027)
        group("Brushed").revolve(
            np.zeros(3),
            axis,
            [
                (half - 0.005, 0.016),
                (half - 0.005, inner + 0.001),
                (half + 0.001, inner + 0.001),
                (half + 0.004, inner - 0.003),
                (half + 0.004, 0.017),
            ],
            32,
            True,
        )
        # 6 Cleveland split-rim hex tie-bolts with stainless washers around the wheel hub.
        bolt_r = 0.063 if nose else 0.058
        for bang in np.arange(6) * (2.0 * np.pi / 6.0) + np.pi / 6.0:
            bp = axis * (half + 0.0005) + bolt_r * (Y * np.cos(bang) + Z * np.sin(bang))
            group("Chrome").bar(bp - 0.001 * axis, bp + 0.0020 * axis, 0.0052, 10)
            group("Fasteners").bar(bp + 0.0016 * axis, bp + 0.0046 * axis, 0.0038, 6)
        # Brass tire inflation valve stem with black rubber cap.
        vp = axis * (half + 0.001) + (bead - 0.014) * Z
        group("Brass").bar(vp - 0.004 * axis, vp + 0.009 * axis, 0.0032, 10)
        group("HardRubber").bar(vp + 0.008 * axis, vp + 0.0125 * axis, 0.0036, 10)


def casting(fork):
    """One tapered U casting with a swept crown, viewed from under the spinner in 0441."""
    profiles = [
        (-0.021, 0, 0.013, 0.014),
        (-0.018, 0, 0.017, 0.032),
        (-0.011, 0, 0.018, 0.045),
        (0.002, 0, 0.018, 0.052),
        (0.021, -0.004, 0.016, 0.052),
        (0.047, -0.009, 0.015, 0.053),
        (0.081, -0.012, 0.014, 0.055),
        (0.104, -0.012, 0.014, 0.060),
        (0.126, -0.010, 0.014, 0.064),
        (0.142, -0.008, 0.014, 0.068),
    ]
    half = [((0.078, y, z), X, width, depth) for z, y, width, depth in profiles]
    for t in np.linspace(0, np.pi / 2, 17):
        c, s = np.cos(t), np.sin(t)
        half.append(((0.078 * c, -0.006 * c, 0.150 + 0.065 * s),
                     c * X + s * Z, 0.014 + 0.003 * s, 0.071 + 0.004 * s))
    rings = []
    for p, normal, width, depth in half:
        uv = rounded(width * 0.89, depth * 0.87, 0.004, 5)
        rings.append(p + np.outer(uv[:, 0], normal) + np.outer(uv[:, 1], Y))
    fork("WhitePaint").loft(rings + [v * [-1, 1, 1] for v in reversed(rings[:-1])])
    fork("WhitePaint").revolve(np.zeros(3), Z, [
        (0.202, 0.036), (0.217, 0.036), (0.224, 0.032), (0.250, 0.031),
        (0.254, 0.035), (0.258, 0.035), (0.259, 0.030)], 36)
    for side in (-1, 1):
        axis = side * X
        fork("Brushed").revolve(np.zeros(3), axis, [
            (0.078, 0.024), (0.090, 0.024), (0.092, 0.022), (0.094, 0.021)], 28)
        fork("Oxide").bar(axis * 0.093, axis * 0.098, 0.010, 6)
        # The grooved tow pins flank the cylinder boss above the tyre.
        fork("WhitePaint").box(.033 * axis + .231 * Z, (.009, .039, .048), .004, 4)
        fork("Forging").revolve(0.234 * Z, axis, [
            (0.035, 0.014), (0.042, 0.014), (0.048, 0.011), (0.056, 0.011),
            (0.058, 0.008), (0.066, 0.008), (0.067, 0.009), (0.069, 0.009)], 20)
        fork("Brushed").bar(axis * 0.068 + 0.234 * Z, axis * 0.071 + 0.234 * Z, 0.008, 6)


def fork(assembly):
    """Retain the axle pivot while the casting and lower links steer as one."""
    fork = assembly.group("LandingGear/NoseWheel/Carrier", "nose_fork")
    casting(fork)
    fork("Brushed").bar(-0.090 * X, 0.090 * X, 0.0135, 24)
    fork("Chrome").revolve(np.zeros(3), Z, [(0.25, 0.025), (0.386, 0.025)], 36)
    knee = np.array([0, -0.186, 0.302])
    for y, z in ((-0.067, 0.245), (-0.052, 0.337)):
        p = y * Y + z * Z
        fork("WhitePaint").box(p - 0.35 * y * Y, (0.031, 0.061, 0.019), 0.007, 4)
        for side in (-1, 1):
            u, v = p + side * 0.019 * X, knee + side * 0.012 * X
            fork("WhitePaint").sweep([u, v], 1, X, section=rounded(0.007, 0.014, 0.003, 3))
            fork("Forging").bar(u - side * 0.005 * X, u + side * 0.009 * X, 0.009, 16)
            fork("Oxide").bar(u + side * 0.008 * X, u + side * 0.011 * X, 0.006, 6)
    fork("Brushed").bar(knee - 0.021 * X, knee + 0.021 * X, 0.008, 14)
    fork("Oxide").bar(knee + 0.021 * X, knee + 0.024 * X, 0.0058, 6)
    fixed = assembly.group("Airframe/NoseStrut", "gear_struts")
    # A hollow housing telescopes over the polished piston, with shimmy dampener clear of cowl.
    # Surveyed with the strut loaded. The upper cylinder stays on the firewall.
    center = np.array(NOSE_AXLE) + 0.053 * Z
    fixed("WhitePaint").revolve(
        center,
        Z,
        [
            (0.338, 0.0254),
            (0.338, 0.039),
            (0.340, 0.041),
            (0.365, 0.033),
            (0.566, 0.033),
            (0.566, 0.0254),
        ],
        28,
        True,
    )
    fixed("Oxide").revolve(
        center, Z, [(0.334, 0.0254), (0.334, 0.031), (0.338, 0.031), (0.338, 0.0254)], 24, True
    )
    damper(fixed, center)


def damper(fixed, center):
    """Fore-and-aft shimmy damper, piston, rod end and upper drag link in 0442."""
    base = center + np.array([0.062, -0.184, 0.3368])
    axis = Y + 0.012 * Z
    fixed("WhitePaint").revolve(base, axis, [
        (-0.002, 0.013), (0.000, 0.018), (0.115, 0.018), (0.116, 0.016),
        (0.118, 0.016), (0.119, 0.020), (0.148, 0.020), (0.150, 0.016)], 24)
    fixed("Chrome").bar(base + 0.149 * axis, base + 0.214 * axis, 0.006, 16)
    end = base + 0.214 * axis
    fixed("Forging").bar(end, center + [0, 0.025, 0.325], 0.013, 16)
    fixed("Oxide").bar(end - 0.018 * Z, end + 0.016 * Z, 0.006, 6)
    fixed("Chrome").bar(end + 0.016 * Z - 0.009 * X, end + 0.016 * Z + 0.009 * X, 0.001, 8)
    mount = center + np.array([0.062, -0.012, 0.363])
    fixed("WhitePaint").bar(mount, center + [0, -0.003, 0.36], 0.018, 18)
    fixed("Chrome").bar(mount, mount + 0.015 * X, 0.009, 6)
    fixed("BrakeSteel").bar(mount, base + [0, 0.009, 0.126], 0.0075, 14)
    fixed("Brushed").bar(mount, mount + [0, -0.047, 0.032], 0.011, 8)
    fixed("WhitePaint").revolve(center, Z, [
        (0.340, 0.041), (0.342, 0.047), (0.367, 0.047), (0.369, 0.043),
        (0.369, 0.032), (0.340, 0.032)], 32, True)
    # The collar ends just above the damper rod in 0442. Only the piston
    # and the lower torque-link pin should show below the dust seal.
    fixed("Oxide").revolve(center, Z, [
        (0.369, 0.033), (0.369, 0.039), (0.372, 0.039), (0.372, 0.033)], 32, True)
    fixed("WhitePaint").revolve(center, Z, [
        (0.372, 0.033), (0.372, 0.040), (0.407, 0.040), (0.411, 0.034),
        (0.411, 0.033)], 32, True)
    boss = center + [0.046, 0.010, 0.391]
    fixed("WhitePaint").bar(boss - 0.023 * X, boss + 0.011 * X, 0.016, 22)
    fixed("Oxide").bar(boss + 0.011 * X, boss + 0.018 * X, 0.008, 6)
    fixed("Forging").bar(base + 0.035 * Y, center + [0.025, -0.162, 0.310], 0.008, 12)
    # Threaded coupling, castellated nut and the pin through the flat on the rod.
    fixed("BrakeSteel").bar(mount, mount - .031 * Y + .021 * Z, .013, 6)
    fixed("Oxide").bar(mount - .032 * Y + .021 * Z, mount - .035 * Y + .023 * Z, .012, 16)
    fixed("Brushed").bar(end - .012 * Z, end - .006 * Z, .0095, 6)
    fixed("BrakeSteel").bar(end - .016 * Z, end - .012 * Z, .0075, 16)
    fixed("Brushed").bar(end - .014 * Z - .014 * X, end - .014 * Z + .014 * X, .0012, 8)


def spring_leg(assembly, side):
    """Fair the main spring between its sill socket and the travelling brake carrier."""
    hand = "Left" if side < 0 else "Right"
    root = np.array([side * 0.486, -0.418, -0.654])
    end = np.array(main_axle(side)) - side * 0.132 * X
    path = "Airframe/MainGearLeg" + hand
    role = "spring_" + hand.lower()
    leg = assembly.group("Airframe", role)("WhitePaint", "MainGearLeg" + hand)
    assembly.origins[path] = end
    # Local X is zero at the axle, and the full signed span at the sill.
    # Loft in parallel YZ sections so wheel travel can flex the leg there.
    rings = []
    for t, width, height, radius in (
        (-0.054, 0.204, 0.112, 0.039),
        (0.001, 0.213, 0.105, 0.038),
        (0.054, 0.174, 0.080, 0.035),
        (0.121, 0.157, 0.062, 0.029),
        (0.212, 0.151, 0.06, 0.029),
        (0.452, 0.136, 0.057, 0.028),
        (0.78, 0.121, 0.056, 0.027),
        (0.904, 0.116, 0.066, 0.031),
        (0.978, 0.100, 0.085, 0.041),
        (1.0, 0.091, 0.084, 0.041),
    ):
        shape = rounded(width, height, radius, 4)
        rings.append(
            (end - root) * (t - 1) + np.outer(shape[:, 0], Y) + np.outer(shape[:, 1], side * Z)
        )
    leg.loft(rings)
    brake_line(assembly, side, hand, root, end)


def brake_line(assembly, side, hand, root, end):
    """Keep the hydraulic hose in the installed spring frame through compression."""
    role = "spring_" + hand.lower()
    # The short rigid elbow follows the carrier. Overlap the flexible
    # line inside the cuff to allow for relative travel under load.
    leg_group = assembly.group("Airframe/" + "MainGearLeg" + hand + "Hardware", role)
    assembly.origins["Airframe/MainGearLeg" + hand + "Hardware/HardRubber"] = end
    assembly.origins["Airframe/MainGearLeg" + hand + "Hardware/Chrome"] = end
    hose_pts = catmull_rom(
        [
            (end - root) * (t - 1) + np.array([0.0, -0.068 + 0.018 * max(t, 0.0), 0.006])
            for t in (-0.054, 0.22, 0.55, 0.85, 0.944)
        ],
        samples_per_seg=4,
    )
    leg_group("HardRubber").sweep(hose_pts, 0.0033, X, 10)
    for idx in (0, 5, 10, 12):
        cp = hose_pts[idx]
        leg_group("Chrome").box(cp + 0.004 * Y, (0.012, 0.016, 0.012), 0.002, 2)
    # A short axle boss and the inboard nut on the moving bracket.
    wheel = "Wheel" + hand
    carrier = assembly.group("LandingGear/" + wheel + "/Carrier", "brake_" + hand.lower())
    carrier("Forging").bar(-side * 0.146 * X, -side * 0.119 * X, 0.032, 18)
    carrier("Brushed").bar(-side * 0.152 * X, -side * 0.146 * X, 0.021, 8)
    carrier("Oxide").bar(-side * 0.155 * X, -side * 0.152 * X, 0.008, 8)
    clamp = -side * 0.147 * X
    carrier("Oxide").revolve(clamp, X, [
        (-0.012, 0.028), (-0.012, 0.034), (0.012, 0.034), (0.012, 0.028)], 32, True)
    carrier("Brushed").bar(clamp + 0.032 * Z, clamp + 0.0347 * Z, 0.0028, 14)
    carrier("Oxide").box(clamp - 0.034 * Y, (0.020, 0.022, 0.018), 0.004, 3)
    bolt = clamp - 0.038 * Y
    carrier("Brushed").bar(bolt, bolt + 0.012 * Z, 0.004, 6)


def brakes(assembly, side):
    name = "WheelLeft" if side < 0 else "WheelRight"
    role = "wheel_left" if side < 0 else "wheel_right"
    carrier = "brake_left" if side < 0 else "brake_right"
    wheel(assembly, name, role, side)
    root = "LandingGear/" + name
    fixed = assembly.group(root + "/Carrier", carrier)
    # Rotor spins with the rim. The bracket, axle and caps follow only suspension travel.
    rotating = assembly.group(root, role)
    rotating("Oxide", "BrakeDisc").revolve(
        np.zeros(3),
        -side * X,
        [(0.086, 0.039), (0.086, 0.096), (0.095, 0.096), (0.095, 0.039)],
        72,
        True,
    )
    # Concentric swept brake-pad wear track + heat-tinted inner hat + 6 rotor mounting bolts.
    rotating("BrakeSteel", "BrakeWearTrack").revolve(
        np.zeros(3),
        -side * X,
        [(0.0856, 0.058), (0.0856, 0.092), (0.0954, 0.092), (0.0954, 0.058)],
        36,
        True,
    )
    rotating("Oxide", "BrakeHat").revolve(
        np.zeros(3),
        -side * X,
        [(0.0834, 0.039), (0.0834, 0.054), (0.0926, 0.054), (0.0926, 0.039)],
        28,
        True,
    )
    for bang in np.arange(6) * (2.0 * np.pi / 6.0):
        rp = -side * 0.088 * X + 0.047 * (Y * np.cos(bang) + Z * np.sin(bang))
        rotating("Fasteners", "BrakeBolts").bar(rp - side * 0.006 * X, rp + side * 0.006 * X, 0.0034, 6)
    fixed("Forging").bar(side * 0.07 * X, -side * 0.142 * X, 0.013, 20)
    fixed("Brushed").bar(side * 0.067 * X, side * 0.075 * X, 0.025, 24)
    fixed("Oxide").bar(side * 0.075 * X, side * 0.082 * X, 0.013, 6)
    caliper(fixed, -side * X)


def weathered_main(assembly, side):
    """Keep the dusty shoulders on the rotating wheel and the clamp on the axle."""
    hand = "Left" if side < 0 else "Right"
    root = "LandingGear/Wheel" + hand
    paints = {
        "Tire": "RunwayDust", "TireSidewall": "DryRubber",
        "BrakeDisc": "RotorRust", "BrakeHat": "BrakeCasting",
        "BrakeWearTrack": "AxleSteel", "Carrier/Forging": "BrakeCasting",
        "Carrier/Brushed": "AxleSteel", "Carrier/BrakeSteel": "AxleSteel",
        "Carrier/Oxide": "OxidisedClamp",
    }
    for part, finish in paints.items():
        key = root + "/" + part
        _, role, joints, label = assembly.metadata[key]
        assembly.metadata[key] = finish, role, joints, label

    axis = -side * X
    wheel = assembly.group(root, "wheel_" + hand.lower())
    fixed = assembly.group(root + "/Carrier", "brake_" + hand.lower())
    # The darker line in each channel is rubber below the abraded
    # tread. Shoulder deposits are short tapered patches on the same
    # facets and rotate with the rim. All films must share the
    # TireSidewall suffix for the loaded tread plane in gear.rs.
    for sign in (-1, 1):
        x = sign*.0215
        wheel("DryRubber", "TireSidewall").revolve(np.zeros(3), X, [
            (x-.0023, .2187), (x-.0023, .21915), (x+.0023, .21915), (x+.0023, .2187)
        ], 56, True)
        mud = wheel("BrakeCasting", "Scuffs/TireSidewall")
        for j, width in [(1, .8), (3, .47), (4, .7), (7, .32), (10, .6), (15, .55),
                         (19, .34), (27, .5), (31, .25), (43, .65), (49, .28), (54, .47)]:
            phase = (j + (7 if sign < 0 else 0) + (2 if side > 0 else 0))*np.pi/28
            a = np.cos(phase)*Y + np.sin(phase)*Z
            b = np.cos(phase+np.pi/28)*Y + np.sin(phase+np.pi/28)*Z
            loops = []
            for t, spread in ((.04, .0007), (width*.43, .002), (width, .0004)):
                v = a + (b-a)*t
                # The mark follows the 55 to 62 mm bevel.
                depth = .058 + .001*(j%3-1) + .002*t
                q = sign*depth*X + (.21625 - (depth-.055)*3.2/7)*v
                d = spread*(sign*X - 3.2/7*v)
                loops.append([q-d, q+d, q+d-.0004*v, q-d-.0004*v][::-sign])
            mud.loft(loops)
    from skin_wear import sidewall
    sidewall(wheel, False)
    # Edge of the swept pad track and the narrow return under the
    # hose fitting. The disc turns. The crimp stays with the carrier.
    for radius in (.059, .091):
        wheel("OxidisedClamp", "RustRidge").revolve(np.zeros(3), axis, [
            (.095,radius+.0005),(.09563,radius+.0004),
            (.09563,radius-.00045),(.095,radius-.00065)], 48, True)
    for y in (.031,.036):
        fixed("OxidisedClamp", "HoseBand").revolve(.126*axis+y*Y+.030*Z,Y,
            [(-.001,.0022),(-.001,.0036),(.001,.0036),(.001,.0022)],10,True)
    # Thin circumferential wear step and the contrasting retaining collar.
    wheel("BrakeCasting", "WearBands").revolve(
        np.zeros(3), axis, [(.090, .095), (.090, .0962), (.091, .0962), (.091, .095)], 72, True)
    fixed("OxidisedClamp", "AxleCollar").revolve(
        np.zeros(3), axis, [(.118, .012), (.118, .017), (.121, .018),
                            (.137, .018), (.139, .017), (.139, .012)], 32, True)
    fixed("AxleSteel", "CollarBolts").bar(.128 * axis + .016 * Z, .128 * axis + .020 * Z, .0035, 6)


def caliper(fixed, axis):
    """Inboard splash shield, two pad carriers, cylinder and exposed pipe in 0430."""
    # The heat shield projects ahead of the disc in 0430. Its rolled edge is
    # eccentric, the axle hole stays concentric. Offsets and radii in metres.
    u, v, _ = frame(axis)
    c, s = circle(72)
    rim = np.outer(c, u) + np.outer(s, v)
    section = ((.107, .031, 0.), (.107, .139, .0155), (.108, .140, .0155),
               (.109, .139, .0155), (.109, .031, 0.))
    fixed("BrakeSteel").loft([x*axis + r*rim + y*Y for x, r, y in section], closed=True)
    for x in (0.080, 0.100):
        fixed("Oxide").box(x * axis + 0.074 * Y, (0.009, 0.036, 0.058), 0.004)
    fixed("Forging").box(0.099 * axis + 0.103 * Y, (0.047, 0.018, 0.071), 0.006, 4)
    fixed("Forging").bar(0.110 * axis, 0.110 * axis + 0.087 * Y, 0.014)
    head = 0.126 * axis + 0.064 * Y
    fixed("Forging").box(head, (0.039, 0.065, 0.052), 0.012, 5, bevel=0.004)
    fixed("WhitePaint").bar(head + 0.015 * axis, head + 0.025 * axis, 0.017, 24)
    for y in (0.037, 0.091):
        u = 0.128 * axis + y * Y + 0.020 * Z
        fixed("Brushed").bar(u, u + 0.012 * Z, 0.006, 6)
    banjo = 0.124 * axis + 0.063 * Y + 0.028 * Z
    fixed("Brushed").bar(banjo - 0.004 * Z, banjo + 0.012 * Z, 0.0065, 10)
    fixed("Forging").bar(banjo - 0.002 * Y, banjo + 0.019 * Y, 0.006, 6)
    # Short ferrules and a saddle clamp on the elbow in 0430.
    fixed("Brushed").bar(banjo-.009*Y, banjo+.003*Y, .0067, 6)
    fixed("Oxide").bar(banjo-.014*Y, banjo-.009*Y, .0055, 8)
    fixed("Oxide").box(.156*axis-.045*Y+.026*Z, (.009,.012,.013), .002, 2)
    fixed("Oxide").sweep(catmull_rom([
        banjo, 0.126 * axis + 0.028 * Y + 0.030 * Z,
        0.138 * axis + 0.024 * Y + 0.009 * Z,
        0.135 * axis + 0.006 * Y], samples_per_seg=5), 0.0027, X, 10)
    fixed("Brushed").sweep(catmull_rom([
        0.129 * axis, 0.121 * axis - 0.029 * Y,
        0.128 * axis - 0.039 * Y + 0.005 * Z,
        0.162 * axis - 0.043 * Y + 0.028 * Z,
        0.183 * axis - 0.054 * Y + 0.044 * Z], samples_per_seg=4), 0.0025, Z, 10)


def build(assembly):
    wheel(assembly, "NoseWheel", "nose_wheel", 0)
    fork(assembly)
    for side in (-1, 1):
        spring_leg(assembly, side)
        brakes(assembly, side)


def unload_springs(assembly):
    """Invert the renderer's parked rotation once, after the cuff and hose are fitted."""
    from stations import BOSS, MAIN_PARK_Z, MAIN_Y, SWING, TRACK_HALF, free_axle

    for name, mesh in assembly.meshes.items():
        role = assembly.metadata[name][1]
        if role not in ("spring_left", "spring_right"):
            continue
        side = -1 if role == "spring_left" else 1
        loaded = np.array([side * (TRACK_HALF - BOSS), MAIN_Y, MAIN_PARK_Z])
        if not np.allclose(assembly.origins[name], loaded, atol=1e-6):
            raise ValueError(f"{name} has a different axle origin")
        assembly.origins[name] = np.array(free_axle(side)) - side * BOSS * X
        c, s = np.cos(SWING), side * np.sin(SWING)
        turn = np.array([[c, 0., s], [0., 1., 0.], [-s, 0., c]])
        mesh.points = [p @ turn.T for p in mesh.points]
        mesh.normals = [n @ turn.T for n in mesh.normals]

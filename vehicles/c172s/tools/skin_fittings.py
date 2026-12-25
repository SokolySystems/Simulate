"""Re-seat the outside equipment on the new plating. No poses copied from a render."""

import numpy as np
import wings
import antennas
import airframe_hardware
import exterior
import undercarriage

from surfaces import X, Y, Z, circle, unit, rounded, catmull_rom
from skin_mesh import Cast, Fasteners, grid, joint, patch, pierce, stud
from skin_foils import aileron_pin, wing_control

from skin_receiver import dorsal_receiver
from stations import GROUND_Z, INCH, main_axle


def aerials(assembly):
    meshes = assembly.meshes
    part = assembly.group("Airframe", "cabin_exterior")
    hw = assembly.group("Airframe/AntennaHardware", "cabin_exterior")
    roof = Cast(meshes["Airframe/CabinTrim"], 2)
    wing = Cast(meshes["Airframe/HighWingTrim"], 2)
    fin = Cast(meshes["Airframe/Fin"])
    cone = Cast(meshes["Airframe/TailCone"], 2)
    for side, name, label in ((1, "Com1Whip", "Right"), (-1, "Com2Whip", "Left")):
        # Fit the visible tips while keeping the flange centres at FS 61.2.
        rake = (0.4565, 0.3624, 0.013) if side > 0 else (0.3978, 0.4507, 0.0235)
        antennas.communication(part, hw, wing, side, name, *rake)
        antennas.navigation(part, hw, fin, side, label)
    antennas.gps_and_oat(part, hw, roof)
    antennas.dorsal_elt(part, hw, cone)
    dorsal_receiver(part, hw, cone)
    antennas.belly_antennas(part, hw, exterior.Skin(assembly.stage, ["GearStruts", "TailCone"], 2))
    p = np.array([0, -5.345, GROUND_Z + 107 * INCH])
    hw("HardRubber").revolve(p, Z, [(-0.05, 0.032), (-0.038, 0.032), (-0.036, 0.028)], 24)
    part("WhitePaint", "BeaconFoot").revolve(
        p, Z, [(-0.082, 0.036), (-0.044, 0.035), (-0.039, 0.032)], 20
    )
    assembly.group("Airframe", "beacon_light")("NavRed", "BeaconLight").revolve(
        p, Z, [(-0.04, 0.030), (-0.032, 0.034), (-0.013, 0.034), (-0.005, 0.031), (0, 0.017)], 24
    )


def supports(assembly, side, hand, wing):
    """Teardrop strut, flared cuffs and a stepped spring cover in the axle frame."""
    root = np.array([0.514 * side, 0.51, -0.427])
    tip = wing.point((2.388 * side, 0.171), -1)
    direction = unit(tip - root)
    strut = assembly.group("Airframe", "wing_strut")("WhitePaint", "LiftStrut" + hand)
    c, s = circle(20)
    section = np.stack((0.073 * c, 0.027 * s * (1 + 0.34 * c)), 1)
    t = np.linspace(0, 1, 17)
    strut.sweep(root + np.outer(t, tip - root), 0.98 + 0.04 * t, Y, section=section)
    for p, d in ((root, direction), (tip, -direction)):
        strut.sweep(
            p + np.outer([-0.063, -0.028, 0.003, 0.025, 0.055, 0.082], d),
            [1.78, 1.77, 1.63, 1.38, 1.14, 1.055],
            Y,
            section=section,
        )
    # Rubber tread and two rolled bands on the lift strut at the refuelling step.
    shoe = assembly.group("Airframe/ExteriorHardware", "wing_strut")
    # Both straps carry an upturned stop on the inboard end (0435, 0458).
    for distance in (0.413, 0.568):
        p = root + distance * direction
        shoe("Enamel").sweep(p + np.outer([-0.007, 0.007], direction), 1.084, Y, section=section)
    norm = unit(np.cross(direction, Y)) * side
    across = unit(np.cross(norm, direction))
    axes = direction, across, norm
    p = root + 0.49 * direction + 0.028 * norm
    shoe("Brushed").box(p, (0.183, 0.067, 0.006), 0.002, 3, axes, 0.001)
    shoe("HardRubber").box(p + 0.0033 * norm, (0.136, 0.063, 0.002), 0.00075, 3, axes)
    shoe("Enamel").box(p - 0.09 * direction + 0.01 * norm,
                       (0.004, 0.067, 0.024), 0.001, 2, axes)
    for d in (-0.077, 0.078):
        stud(shoe("Fasteners"), p + d * direction + 0.003 * norm, norm, 0.004)
    end = np.array(main_axle(side)) - side * 0.132 * X
    spring = assembly.group("Airframe", "spring_" + hand.lower())("WhitePaint", "MainGearLeg" + hand)
    assembly.origins["Airframe/MainGearLeg" + hand] = end
    center = np.array([side * 0.486, -0.418, -0.518])
    rings = []
    # The three heads move together by 9.1 mm toward the axle in the
    # parked 0430 overlay. Blend the shift out at either end of the cover.
    lap_shift = .0138 * (end - center) - .001 * Y
    for t, w, h in [
        (-0.054, 0.226, 0.127),
        (0, 0.22, 0.115),
        (0.035, 0.195, 0.095),
        (0.09, 0.159, 0.072),
        (0.16, 0.155, 0.069),
        (0.31, 0.148, 0.065),
        (0.5, 0.137, 0.062),
        (0.69, 0.113, 0.06),
        (0.82, 0.108, 0.058),
        (0.859, 0.105, 0.055),
        (0.872, 0.104, 0.055),
        (0.901, 0.094, 0.053),
        (0.918, 0.077, 0.051),
        (0.934, 0.056, 0.048),
        (0.955, 0.045, 0.042),
        (0.975, 0.041, 0.038),
        (1, 0.040, 0.037),
    ]:
        # Forward and aft edges from transverse profiles through 0430.
        aft = np.interp(t, [.50, .69, .82, .87, .901, .918, .934, .955, .975],
                       [0, .017, .020, .016, .013, .009, .004, .002, 0])
        rings.append(
            (end - center) * (t - 1)
            + lap_shift * np.interp(t, [.65, .80, .901, 1], [0, 1, 1, 0])
            + np.outer(0.5 * w * c - aft, Y)
            + np.outer(side * 0.5 * h * s * (1 + 0.22 * c), Z)
        )
    spring.loft(rings)
    undercarriage.brake_line(assembly, side, hand, center, end)
    layer = assembly.group("Airframe/ExteriorHardware", "gear_struts")
    layer("Enamel").sweep(
        center + np.outer([-0.08, -0.03, 0, 0.036, 0.065], unit(end - center)),
        [1.66, 1.63, 1.5, 1.3, 1.15],
        Y,
        section=section * [1, 1.6],
    )
    travel = end - center
    axle_cuff(assembly, side, hand, end, travel, spring, lap_shift)
    if side == -1:
        pad = center + 0.35 * travel + 0.043 * Z
        layer("Forging").box(pad, (0.091, 0.136, 0.015), 0.006, 3)
        for y in np.linspace(-0.059, 0.059, 14):
            layer("Brushed").bar(pad + [-0.042, y, 0.008], pad + [0.042, y, 0.008], 0.0026, 6)
        layer("Forging").bar(pad - 0.032 * Z, pad, 0.022, 16)


def axle_cuff(assembly, side, hand, end, travel, spring, lap_shift):
    """Rolled overlap and three countersunk buttons on the outboard boot in 0430."""
    group = assembly.group("Airframe", "spring_" + hand.lower())

    def part(material, leaf):
        assembly.origins["Airframe/" + leaf + hand] = end
        return group(material, leaf + hand)

    c, s = circle(32)

    def ring(dx, extra):
        # A slightly raked joint. The inboard sheet ends on the axle boot.
        x = .087 - .003 * c + .006 * c**2 + dx
        y = -.016 + (.053 + extra) * c
        z = (.028 + extra) * s * (1 + .22 * c)
        return lap_shift + np.outer(x / abs(travel[0]), -travel) + np.outer(y, Y) + np.outer(side * z, Z)

    cuff = part("Enamel", "AxleCuff")
    cuff.loft([ring(-.016, -.004), ring(-.011, .001), ring(-.0013, .001),
               ring(-.0007, -.0015)], caps=False)
    part("LapEdge", "CuffLap").loft(
        [ring(-.0013, .0011), ring(0, .0011), ring(.0004, -.0015)], caps=False
    )
    surface = Cast(cuff, 2)
    bolts = part("Fasteners", "CuffBolts")
    for x, y in ((.0774, .0140), (.0796, -.0310), (.0844, -.0646)):
        p, n = surface.seat(np.array([-side * x, y]) + lap_shift[:2], 1)
        stud(bolts, p, n if n[2] > 0 else -n, .0042)
    # Flush rivets just inboard of the removable cuff, on the leg skin.
    host = Cast(spring, 2)
    heads = Fasteners(part("Rivet", "CuffRivets"))
    for x, y in ((.0872, .014), (.0893, -.031), (.0959, -.0646)):
        heads.head(*host.seat(np.array([-side * x, y]) + lap_shift[:2], 1))
    if side < 0:
        pressure_mark(part("LapEdge", "Inflation"), host, lap_shift)


def pressure_mark(ink, leg, lap_shift):
    """Faded port leg marking. Baseline and cap line measured on the loaded spring."""
    loops = {
        "3": [[(0, 7), (.5, 9), (2, 10), (4.5, 10), (6, 9), (6.5, 7), (6, 6),
               (5, 5.3), (6.5, 4), (6.5, 2), (5, .3), (3, 0), (1, .5), (0, 2),
               (0, 3), (1.6, 3), (2, 1.8), (3.2, 1.4), (4.6, 1.9), (5, 3),
               (4.5, 4.2), (2.5, 4.5), (2.5, 5.9), (4.3, 6.1), (4.9, 7.3),
               (4.5, 8.3), (3, 8.6), (1.9, 8.2), (1.6, 7)]],
        "8": [[(2, 0), (.5, 1), (0, 3), (.6, 4.5), (1.5, 5.2), (.3, 6.5),
               (.3, 8.2), (1.8, 9.8), (4.6, 10), (6.3, 8.6), (6.5, 6.7),
               (5.2, 5.2), (6.6, 4), (6.8, 2.2), (5.6, .5), (4, 0)]],
        "P": [[(0, 0), (1.5, 0), (1.5, 4), (5.5, 4), (7.5, 5), (8, 7),
               (7.5, 9), (5.6, 10), (0, 10)],
              [(1.5, 5.4), (5.1, 5.4), (6.3, 6), (6.3, 8), (5.2, 8.6), (1.5, 8.6)]],
        "S": [[(0, 3), (1.6, 3), (2, 2), (3.7, 1.4), (5.7, 1.8), (6.4, 2.8),
               (6.2, 3.7), (1.5, 5.1), (.3, 6.4), (.3, 8.2), (1.8, 9.6),
               (4, 10), (6.1, 9.6), (7.5, 8.4), (7.6, 7), (6, 7), (5.6, 8),
               (4, 8.6), (2.4, 8.2), (1.9, 7), (2.7, 6.2), (6.8, 5.1),
               (8, 4), (8, 2), (6.7, .6), (4, 0), (1.5, .4), (.2, 1.6)]],
        "I": [[(0, 0), (1.5, 0), (1.5, 10), (0, 10)]],
    }
    c, s = circle(10)
    for h, r in ((2.9, 1.8), (7.2, 1.6)):
        loops["8"].append(np.column_stack((3.35 + r * c, h + 1.45 * s)))
    for letter, left in zip("38PSI", (0, 7.35, 18.4, 27.35, 36.5)):
        rings = []
        for loop in loops[letter]:
            u, v = np.asarray(loop).T
            xy = lap_shift[:2] + [.1276, -.0116] + np.outer((u + left) / 38, [.0005, -.0226])
            xy += np.outer(v, [.00054, -.00001])
            rings.append(np.array([leg.point(p, 1, .00027) for p in xy]))
        patch(ink, rings[0], rings[1:])


def hinges(part, side):
    """Swaged door hinge leaves. Station pairs in mm from 0435, 0457 and 0458."""
    n = side * X
    upper = [
        (462, 147), (462, 123), (436, 145.5), (411, 144),
        (390, 142.4), (336, 138.5), (256, 123), (439, 121),
        (414, 119.5), (394, 118.4), (348, 116),
        (373, 141), (302, 135.5), (369, 117.6), (319, 117), (286, 118),
    ]
    lower = [(489, -276), (489, -300), (465, -276), (465, -301),
             (443, -276), (443, -300), (421, -287)]
    for high, y, z, holes in ((True, 0.472, 0.136, upper), (False, 0.499, -0.289, lower)):
        p = 0.538 * n + y * Y + z * Z
        axes = -side * Y, n, Z
        part("WhitePaint").box(p + 0.020 * Y, (0.047, 0.006, 0.042), 0.017, 5, axes, 0.001)
        for dy, dz in ((0.022, 0.012), (0.034, 0.006), (0.029, -0.013)):
            stud(part("Fasteners"), p + 0.003 * n + dy * Y + dz * Z, n, 0.0047)
        # Narrow the stamped leaf towards the last button. Each station is a closed section.
        span = 0.224 if high else 0.084
        end = p - span * Y - (0.014 if high else 0.0) * Z
        sections = []
        for t, h in ((0, 0.019), (0.52, 0.017), (0.84, 0.014), (0.97, 0.009), (1, 0.003)):
            ring = rounded(0.006, 2 * h, 0.0024, 3)
            sections.append(p + t * (end - p) + np.outer(ring[:, 0], X) + np.outer(ring[:, 1], Z))
        part("WhitePaint").loft(sections)
        part("Enamel").bar(p + 0.004 * n - 0.011 * Y, end + 0.004 * n + 0.024 * Y,
                           0.006, 14, 0.002)
        for u, v in holes:
            stud(part("Enamel"), 0.541 * n + 0.001 * (u * Y + v * Z), n, 0.0028)
        pin = p + (0.006 if high else 0.016) * n
        if not high:
            part("Enamel").bar(p + 0.006 * n, pin, 0.010, 12)
        for dz in (-0.017, 0, 0.017):
            part("WhitePaint").bar(pin + (dz - 0.0077) * Z, pin + (dz + 0.0077) * Z, 0.007, 16)
        part("Chrome").bar(pin - 0.027 * Z, pin + 0.027 * Z, 0.004, 12)


def door_latch(part, door, side):
    """Flush latch pans and the separate port lock barrel, 0435 and 0458."""
    n = side * X
    axes = (-side * Y, n, Z)
    lever_y = -0.34 if side < 0 else -0.226
    p = door.point((-0.292, 0.091), side, 0.0008)
    part("Enamel").box(p, (0.163, 0.004, 0.043), 0.008, 4, axes, 0.001)
    part("DoorSeal").box(p + 0.0007 * n, (0.153, 0.005, 0.036), 0.006, 4, axes)
    q = door.point((lever_y, 0.091), side, 0.004)
    part("Brushed").bar(q + 0.013 * Z, q - 0.007 * Z, 0.009, 16)
    part("Brushed").box(q + 0.005 * n, (0.016, 0.017, 0.050), 0.004, 4, axes, 0.001)
    lever = [q + a * n + b * Z for a, b in (
        (0.010, 0.013), (0.016, 0.011), (0.023, 0.001), (0.028, -0.029), (0.026, -0.045)
    )]
    part("Chrome").sweep(catmull_rom(lever, 4), 1, Y, section=rounded(0.010, 0.006, 0.002, 4))
    if side < 0:
        part("Enamel").box(p + 0.027 * Y + 0.004 * n, (0.094, 0.0028, 0.029),
                           0.004, 3, axes, 0.0008)
        lock = door.point((-0.166, 0.110), side)
        part("Brushed").revolve(lock, n, [
            (-0.002, 0.013), (0.002, 0.013), (0.005, 0.011), (0.006, 0.009)
        ], 24)
        shaft = lock + 0.006 * n
        part("Oxide").bar(shaft - 0.006 * Z, shaft + 0.006 * Z, 0.0015)
    for y, z in ((-0.382, 0.098), (-0.382, 0.074), (-0.317, 0.118), (-0.267, 0.117),
                 (-0.228, 0.117), (-0.202, 0.099), (-0.202, 0.075), (-0.244, 0.063),
                 (-0.302, 0.060), (-0.355, 0.060)):
        stud(part("Fasteners"), door.point((y, z), side), n, 0.0028)


def luggage_latch(hw, door):
    """0446 closed. In 0466 the aft release has been pulled out of its seat."""
    cylinder, n = door.seat((-1.5884, -0.3326), -1)
    hw("Brushed").revolve(cylinder, n, [
        (-0.002, 0.0103), (0.001, 0.0103), (0.0015, 0.0097), (0.005, 0.0093), (0.006, 0.008)
    ], 32)
    hw("Oxide").bar(cylinder + 0.005 * n, cylinder + 0.0065 * n, 0.0072, 24)
    tangent = unit(np.cross(n, Z))
    hw("Chrome").box(cylinder + 0.0066 * n, (0.0006, 0.008, 0.0012),
                     axes=(n, tangent, np.cross(n, tangent)))
    for y, z, r in ((-1.6221, -0.3336, 0.016), (-1.6575, -0.3355, 0.0105)):
        seat, n = door.seat((y, z), -1)
        hw("Oxide").bar(seat - 0.002 * n, seat + 0.0011 * n, r, 32)
        hw("Brushed").revolve(seat, n, [
            (0.0008, r - 0.0005), (0.0016, r - 0.0005), (0.002, r - 0.0012)
        ], 32)
    for y, z in ((-1.6456, -0.3256), (-1.6799, -0.3282), (-1.644, -0.347), (-1.6774, -0.3495)):
        stud(hw("Brass"), *door.seat((y, z), -1), 0.0026)


def boarding(assembly):
    door = Cast(assembly.meshes["Airframe/CabinStripe"])
    wall = Cast(assembly.meshes["Airframe/CabinWhite"])
    hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    for s in (-1, 1):
        n = s * X
        side = "Left" if s < 0 else "Right"
        part = assembly.group("Airframe/Doors/" + side, "cabin_exterior")
        door_latch(part, door, s)
        hinges(part, s)
        p = wall.point((0.762, -0.427), s)
        hw("WhitePaint").box(p + 0.032 * n, (0.081, 0.131, 0.005), 0.002, 3)
        hw("HardRubber").box(p + 0.034 * n + 0.0026 * Z, (0.073, 0.126, 0.0018), 0.001, 2)
        hw("Brushed").box(p - 0.019 * Z, (0.012, 0.128, 0.041), 0.003, 3)
        for along in (-.049, .049):
            foot = p + along * Y
            stud(hw("Fasteners"), foot - .03 * Z + .005 * n, n, .0036)
            hw("Brushed").sweep([foot + .002 * n - .036 * Z,
                                 foot + .064 * n - .004 * Z], .0024, Y, 8)
    luggage_latch(assembly.group("Airframe/Doors/Baggage", "cabin_exterior"), door)
    for uv, side in [((0.933, -0.0725), -1), ((0.987, 0.141), 1)]:
        host = Cast(assembly.meshes["Airframe/NoseCowlingWhite"]) if side > 0 else wall
        p, n = host.seat(uv, side)
        hw("Brushed").bar(p - 0.002 * n, p + 0.002 * n, 0.017 if side < 0 else 0.008, 24)
        hw("Oxide").bar(p, p + (0.0025 if side < 0 else 0.021) * n, 0.0025, 10)
    belly = Cast(assembly.meshes["Airframe/GearStruts"], 2)
    for loc in ((-0.082, 0.891), (0.082, 0.891), (0, 0.39)):
        p, n = belly.seat(loc, -1)
        hw("Brass").revolve(p, n, [(-0.002, 0.011), (0.002, 0.011), (0.005, 0.006)], 12)
        hw("Heat").bar(p, p + 0.007 * n, 0.003, 8)
    p = Cast(assembly.meshes["Airframe/TailCone"], 2).point((0, -4.45), -1)
    tie(hw, p, X)


def tie(hw, p, normal):
    hw("Forging").bar(p + 0.005 * Z, p - 0.021 * Z, 0.014, 10)
    a, b = circle(16)
    ring = p - 0.04 * Z + 0.024 * (np.outer(a, np.cross(Z, normal)) + np.outer(b, Z))
    hw("Brushed").sweep(ring, 0.005, normal, 7, True)


def track(hw, wing, heads, x, y):
    """Paired guide lips over a narrow dark channel at the flap cove, 0478."""
    # The lips project aft of the wing return, offset from the two rivet rows.
    p = wing.point((x + np.copysign(.002, x), y + .0206), -1)
    hw("Oxide", "SlotReturn").box(
        p - .0206 * Y + .004 * Z, (.150, .002, .015), .0008, 3
    )
    hw("Oxide", "TrackBed").box(p - .0012 * Z, (.0145, .053, .0028), .001, 3)
    hw("Forging", "Runner").box(p - .0027 * Z, (.0117, .052, .0016), .0007, 3)
    for sign in (-1, 1):
        u = p + .00655 * sign * X
        hw("Enamel", "Guide").box(u - .0022 * Z, (.0014, .053, .004), .0006, 3)
        for dx, dy in ((.0127, .005), (.0127, .048), (.0127, .083)):
            heads.head(*wing.seat((x + sign * dx, y + dy), -1))
    hw("Forging", "GuideStop").box(p + .0265 * Y - .002 * Z, (.013, .002, .004), .0007, 2)
    pivot = x * X - .885 * Y + .68 * Z
    hw("Forging").bar(p + .005 * Z, pivot, .0045, 12)


def sump(hw, wing, heads, s):
    """Inboard drain, sheet overlap and short vent, provisionally located from 0431."""
    from skin_rivets import lap

    origin = np.array([.858 * s, -.489])
    for dy, row in (
        (0, (-101.6, -76.2, -50.8, -25.4, 0, 25.4, 37.4, 46.4, 61, 68, 91)),
        (15.4, (-54, -44, -27, -7, 10, 27, 46, 67, 91)),
        (49, (-67, -47, -26, -4, 18)),
    ):
        for dx in row:
            heads.head(*wing.seat(origin + .001 * np.array([s * dx, dy]), -1))
    panel = hw("Seam", "SparSeam")
    for delta in (.0048, .044):
        lap(panel, wing, -1, (.616 * s, origin[1] - delta), (2.54 * s, origin[1] - delta))
    p, n = wing.seat((.82235 * s, -.46063), -1)
    hw("BrakeSteel", "SumpBase").revolve(p, n, [(-.002,.009),(.001,.009),(.003,.006)], 24)
    hw("Brass", "DrainBody").bar(p, p + .005 * n, .0057, 6)
    hw("Oxide", "DrainBore").bar(p + .004 * n, p + .0054 * n, .003, 16)
    stud(hw("Fasteners"), *wing.seat((.8729 * s, -.49703), -1), .0039)
    p, n = wing.seat((.9132 * s, -.534), -1)
    hw("Brushed", "Vent").revolve(p, n, [
        (-.002, .0049), (.023, .0049), (.023, .0042), (-.002, .0042)
    ], 20, True)
    hw("Oxide", "VentBore").bar(p, p + .004 * n, .0043, 20)


def ports(assembly, wing):
    hw = assembly.group("Airframe/WingServices", "wing_hardware")
    base = assembly.meshes["Airframe/HighWingTrim"]
    skin = Cast(base, 2)
    wings.pitot_ports(base, skin, hw)
    # Recessed push fitting between the inspection covers.
    push, n = skin.seat((-1.596, 0.062), -1)
    hw("Brushed").revolve(push, n, [(-0.001, 0.010), (0.001, 0.011), (0.003, 0.008)], 24)
    hw("Heat").bar(push, push + 0.0035 * n, 0.006, 20)
    hw("Brass").bar(push, push + 0.005 * n, 0.0025, 12)
    a, b = circle(36)
    for s, hand in ((-1, "Left"), (1, "Right")):
        supports(assembly, s, hand, wing)
        heads = Fasteners(assembly.group("Airframe/Rivets", "wing_hardware")("Rivet", "Spar" + hand))
        sump(hw, wing, heads, s)
        wings.fresh_air_scoop(assembly.stage, hw, s)
        tie(hw, wing.point((s * 2.473, 0.065), -1), Y)
        for x, y in ((0.89, -0.34), (1.91, -0.41), (2.93, -0.32), (3.61, -0.42), (4.55, -0.38)):
            uv = [s * x, y]
            rings = [
                np.array([skin.point(uv + r * q, -1) for q in np.stack((a, b), 1)])
                for r in (0.068, 0.066)
            ]
            pierce(base, uv, 0.077, 2, -1, rings[0])
            joint(hw("Seam"), *rings, -Z)
            hw("Enamel").cap(rings[1][::-1])
            for i in (9, 21, 33):
                stud(hw("Fasteners"), skin.point(uv + 0.055 * np.array([a[i], b[i]]), -1), -Z, 0.0052)
        for x, y in ((0.95, 0.14), (1.78, 0.14), (1.48, -0.46), (2.16, -0.44)):
            p = wing.point((s * x, y), -1)
            hw("Brass").bar(p + 0.002 * Z, p - 0.006 * Z, 0.009, 8)
            hw("Oxide").bar(p, p - 0.009 * Z, 0.004, 6)
        cap = wing.point((s * 1.51, -0.1), 1)
        hw("Brushed").bar(cap - 0.005 * Z, cap + 0.001 * Z, 0.051, 36)
        hw("Heat").revolve(cap, Z, [(0, 0.043), (0.0016, 0.043), (0.002, 0.039)], 32)
        hw("Brushed").bar(cap + 0.001 * Z, cap + 0.0027 * Z, 0.037, 32)
        hw("Oxide").box(cap + 0.0047 * Z, (0.015, 0.060, 0.005), 0.002, 3)
        for x in (0.97, 2.156, 2.82, 3.74, 4.96):
            y = wing_control(x, x < 2.58)[4] + 0.009
            p = wing.point((s * x, y), -1)
            if x < 2.58:
                track(hw, wing, heads, s * x, y - .009)
                continue
            hw("Enamel").box(p + 0.033 * Y, (0.027, 0.081, 0.026), 0.008, 2)
            hw("Forging").bar(p + 0.06 * Y, p - 0.007 * Y, 0.007, 8)
            axis = s * x * X + aileron_pin(x)
            hw("Forging").bar(p + 0.016 * Y, axis, 0.006, 7)


def clevis_seat(hw, moving, p, q, station):
    """Painted spar face, bearing, pivot bolt and paired thin cheeks in 0474–77."""
    from skin_foils import socket_setback

    fixed = hw("Forging")
    fixed.box(p + 0.033 * Y, (0.043, 0.010, 0.047), 0.003, 3)
    fixed.box(p + 0.014 * Y, (0.003, 0.045, 0.029), 0.0012, 3)
    # Rolled hinge sockets show their dark internal webs in 0474–0477.
    span = .057 if station > 1 else .041
    setback = socket_setback(station)
    floor = q - .019 * Z + (.026 - setback) * .5 * Y
    moving("Oxide", "SocketFloor").box(floor, (span, .018 + setback, .002), .00065, 2)
    moving("Oxide", "SocketWeb").box(q - (setback - .004) * Y, (span, .002, .056), .0007, 2)
    # The folded forward edge of the pressed skin covers the base of the
    # clevis. A narrow rolled hem continues across the adjoining nose.
    edge = moving("Enamel", "SocketHem")
    edge.box(q - (setback + .0018) * Y + .0295 * Z, (span + .002, .006, .002), .0007, 2)
    if station > 1:
        hw("Enamel", "TipReturn").box(p + .016 * Y + .031 * Z, (.061, .004, .005), .001, 3)
    for side in (-1, 1):
        foot = p + 0.012 * side * X + 0.028 * Y + 0.012 * Z
        hw("Fasteners").bar(foot, foot - 0.0016 * Y, 0.0038, 12)
        jaw = q + side * 0.004 * X
        moving("Forging", "Clevis").box(
            jaw - 0.011 * Y, (0.002, 0.038, 0.017), 0.0009, 3
        )
        moving("Brushed", "Bushing").bar(jaw - 0.0016 * X, jaw + 0.0016 * X, 0.008, 24)
    for side in (-1, 1):
        mount = q + .012 * side * X - (setback - .007) * Y
        moving("Forging", "SocketHeel").box(mount, (.012, .007, .028), .001, 2)
        moving("BrakeSteel", "HeelBolts").bar(mount + .013 * Z, mount + .015 * Z, .0022, 10)
    hw("BrakeSteel").bar(p - 0.012 * X, p + 0.011 * X, 0.0042, 20)
    hw("Fasteners").bar(p - 0.010 * X, p - 0.006 * X, 0.0067, 6)
    hw("Brushed").bar(p + 0.006 * X, p + 0.009 * X, 0.0068, 6)
    if station > 1:
        pin = p + 0.011 * X
        hw("Brushed").sweep([pin - 0.006 * Z, pin + 0.006 * Z,
                             pin + 0.005 * X + 0.008 * Z], 0.00075, Y, 8)


def root_fillet(hw, side):
    """Rolled cover over the stabilizer spar and the aft bearing web (0450)."""
    # The aft ear ends above the torque tube. Roll the flange out onto
    # the stabilizer as the section grows towards the shoulder of the fin.
    rings = []
    for y, inner, outer, crown, lip in (
        (-4.852, .031, .055, -.151, -.180),
        (-4.846, .030, .065, -.138, -.187),
        (-4.828, .030, .079, -.132, -.190),
        (-4.805, .032, .125, -.125, -.193),
        (-4.780, .034, .133, -.119, -.184),
        (-4.731, .041, .136, -.110, -.169),
        (-4.646, .053, .140, -.096, -.156),
        (-4.516, .055, .136, -.088, -.148),
        (-4.404, .050, .129, -.079, -.153),
        (-4.329, .034, .105, -.081, -.170),
    ):
        t = np.linspace(0, np.pi / 2, 11)
        x = inner + (outer - inner) * (1 - np.cos(t))
        z = lip + (crown - lip) * (1 - np.sin(t))
        edge = np.column_stack((side * x, np.full_like(x, y), z))
        rings.append(np.vstack((edge, edge[::-1] - side * .0012 * X - .0012 * Z)))
    hw("Enamel", "Saddle").brow(rings[::side], hard_sides=True)
    for ring in rings[1::2]:
        v = unit(side * X + .25 * Z)
        stud(hw("Fasteners", "SaddleScrews"), ring[2], v, .004)


def root_sheet(moving, skin, pressed, side):
    """Short inboard bead, clipped doubler and two lines of fasteners in 0450–51."""
    # The angled edge runs into the first stamping. Terminate it on the
    # flat before the cut and keep the long pressings on the main loft.
    for face in (-1, 1):
        sections = []
        for y, h in ((-.021, -.0001), (-.033, .0021), (-.097, .0023),
                     (-.153, .0021), (-.175, -.0001)):
            sections.append([
                skin.point((side * (.136 + dx), y), face, h * k - .00008)
                for dx, k in ((-.005, 0), (-.002, .87), (0, 1), (.002, .87), (.005, 0))
            ])
        grid(moving("Enamel", "RootBead"), sections, side * face > 0)
        for x in (.103, .124, .148):
            pressed.head(*skin.seat((side * x, -.031), face))
        for y in np.arange(-.105, -.526, -.072):
            pressed.head(*skin.seat((side * (.094 - .21 * y), y), face))
        for x in (.153, .187, .234, .265):
            pressed.head(*skin.seat((side * x, -.102), face))

    # A separate rolled nose meets the top sheet in a thin straight lap.
    lap = moving("LapEdge", "InboardSeam")
    grid(lap, [[skin.point((side * x, y), 1, .00026) for x in np.linspace(.093, .471, 181)]
               for y in (-.020, -.0192)], side < 0)


def tail_hinges(assembly):
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    from skin_foils import CLEVISES, ELEV

    moving = assembly.group("ControlSurfaces/Elevator", "elevator")
    skin = Cast(assembly.meshes["ControlSurfaces/Elevator/Surface"], 2)
    from skin_foils import TRIM_EDGES, ELEV_BEADS, trim_line, elev_te_y
    pressed = Fasteners(moving("Rivet", "Pressings"))
    flap = Cast(assembly.meshes["ControlSurfaces/Elevator/TrimTab/Surface"], 2)
    tab = assembly.group("ControlSurfaces/Elevator/TrimTab", "elevator",
                         assembly.metadata["ControlSurfaces/Elevator/TrimTab/Surface"][2])
    tab_heads = Fasteners(tab("Rivet", "Pressings"))
    for s in (-1, 1):
        root_sheet(moving, skin, pressed, s)
        # Each pressing has a pair of button runs, one on each flat shoulder.
        for x in (b + offset for b in ELEV_BEADS for offset in (-0.012, 0.012)):
            if min(abs(x - c) for c in CLEVISES) > 0.063:
                for face in (-1, 1):
                    pressed.head(*skin.seat((s * x, -0.031), face))
            for face in (-1, 1):
                if s > 0 and TRIM_EDGES[0] <= x <= TRIM_EDGES[1]:
                    if x <= TRIM_EDGES[0] + .003 or x >= TRIM_EDGES[1] - .003:
                        continue
                    tab_heads.head(*flap.seat((x, elev_te_y(x) + 0.009), face))
                    tab_heads.head(*flap.seat((x, trim_line(x) - 0.013), face))
                    pressed.head(*skin.seat((x, trim_line(x) + 0.011), face))
                elif s < 0 or not TRIM_EDGES[0] - .004 < x < TRIM_EDGES[1] + .004:
                    pressed.head(*skin.seat((s * x, elev_te_y(x) + 0.009), face))
        for station in CLEVISES:
            x = s * station
            q = x * X
            p = q + ELEV
            clevis_seat(hw, moving, p, q, station)
            # Folded return in shadow, behind the bearing. Leave the U open below.
            hw("Oxide", "SparWell").box(p + .034 * Y, (.058, .005, .055), .002, 3)
            for sign in (-1, 1):
                if station > 1:
                    continue
                pitch = {
                    CLEVISES[0]: (0.0254, 0.0508),
                    CLEVISES[1]: (0.0165, 0.0395),
                }[station]
                for offset in pitch:
                    for face in (-1, 1):
                        setback = 0.0267 if station < 0.6 else 0.030 + 0.001 * (offset > 0.03)
                        pt, n = skin.seat((x + sign * offset, -setback), face)
                        stud(moving("Fasteners", "HingeScrews"), pt, n, 0.004)
        # Outside pocket has a flush row and a single large screw on the fixed lip.
        for x in (1.465, 1.492, 1.519, 1.538):
            pressed.head(*skin.seat((s * x, -0.031), 1))
        stud(hw("Fasteners", "HornBolts"), np.array([1.4674 * s, -4.8187, -.1853]), Z, 0.0051)
        # The torque tube is concentric with the elevator hinge. End each
        # half at the bearing before the swept rudder nose (0450).
        root_fillet(hw, s)
        p = ELEV + .052 * s * X
        hw("Enamel", "RootSeat").bar(
            ELEV + .025 * s * X + .025 * Y, p + .007 * Y, .035, 26
        )
        hw("Oxide", "RootBush").bar(p, p + s * .005 * X, .026, 26)
        hw("Enamel", "RootSleeve").bar(p + s * .005 * X, p + s * .010 * X, .023, 26)
        moving("Enamel", "TorqueTube").bar(s * .053 * X, s * .135 * X, .0185, 28)
        for end in (.061, .082):
            moving("Enamel", "RootRing").bar(s * end * X, s * (end + .004) * X, .020, 28)
        # The exposed fork is on the fixed side, below the root bearing.
        end = ELEV + .050 * s * X - .066 * Z - .002 * Y
        hw("Enamel", "RootLink").bar(end + .091 * Y - .025 * Z, end, .007, 18)
        hw("BrakeSteel", "RootPivot").bar(end - .009 * X, end + .009 * X, .009, 18)
        stud(hw("Fasteners", "RootBolts"), end + s * .009 * X, s * X, .005)
    from skin_foils import fin_aft
    for z in (-0.041, 0.665, 1.205):
        p = np.array([0, fin_aft(z), z])
        for dz in (-0.013, 0.013):
            hw("Forging").bar(p + 0.055 * Y + dz * Z, p - 0.018 * Y + dz * Z, 0.0075, 12)
        axis = unit(Z - 0.5 * Y)
        q = p - 0.013 * Y
        hw("Brushed").bar(q - 0.025 * axis, q + 0.025 * axis, 0.009, 12)


def emitter_board(assembly, part, p, n, hand, nav, sign):
    """Ceramic LED carriers canted independently on the fore and aft faces."""
    rake = np.deg2rad(47.28 if sign > 0 else 88.38)
    normal = np.cos(rake) * n + sign * np.sin(rake) * Y
    tangent = np.cross(normal, Z)
    axes = tangent, normal, Z
    center = p + 0.01962 * n + sign * 0.02517 * Y + 0.00192 * Z
    part("AnodizedBlack").box(center - 0.003 * normal, (0.023, 0.004, 0.018),
                              0.0016, 3, axes, 0.0006)
    part("WhitePaint").box(center - 0.0011 * normal, (0.022, 0.001, 0.0155), 0.0004, 2, axes)
    if sign > 0:
        lamp = assembly.group("Airframe", "cabin_exterior")(nav, "NavLight" + hand)
    else:
        lamp = assembly.group("Airframe", "beacon_light")("LensClear", "Strobe" + hand)
    for i in (-1, 0, 1):
        for j in (-1, 0, 1):
            q = center + 0.007384 * i * tangent + 0.005122 * j * Z
            lamp.revolve(q, normal, [(-0.0008, 0.00225), (0, 0.00225),
                                      (0.00053, 0.00184), (0.00075, 0.0011)], 12)


def tip_lens(assembly, part, p, n, hand, nav):
    """Cast shoe, gasket, reflector and clear moulding. Dimensions from the 0456 board fit."""
    c, t = circle(56)
    rim = np.outer(0.06178 * c, Y) + np.outer(0.02710 * t * (1 + 0.364 * c), Z)
    if n[0] < 0:
        rim = rim[::-1]
    part("WhitePaint").loft([p + h * n + k * rim for h, k in (
        (-0.073, 1.27), (-0.045, 1.26), (-0.026, 1.22), (-0.008, 1.15),
        (0, 1.10), (0.0028, 1.045))])
    part("DoorSeal").loft([p + h * n + rim for h in (0.002, 0.0044)])
    part("Chrome").loft([p + h * n + 0.976 * rim for h in (0.004, 0.00594)])
    stud(part("Fasteners"), p + 0.00594 * n - 0.05596 * Y, n, 0.004)
    # Bright middle partition and the two return flanges behind the chips.
    part("Brushed").box(p + 0.012 * n, (0.014, 0.047, 0.021), 0.005, 5, bevel=0.0018)
    for z in (-0.010, 0.012):
        part("Chrome").box(p + 0.014 * n + z * Z, (0.015, 0.046, 0.002), 0.001, 3)
    for sign in (-1, 1):
        emitter_board(assembly, part, p, n, hand, nav, sign)
        q = p + 0.019 * n + sign * 0.014 * Y + 0.002 * Z
        stud(part("Fasteners"), q, n, 0.0032)
    lens = assembly.group("Airframe/WingLights", "cabin_glass")("CoverGlass", "TipLens" + hand)
    lens.loft([p + 0.004 * Y + h * n + k * rim for h, k in (
        (0.0058, 0.881), (0.014, 0.871), (0.022, 0.852), (0.026, 0.809),
        (0.029, 0.752), (0.031, 0.651), (0.032, 0.519), (0.0325, 0.311))])


def lamps(assembly):
    wing = assembly.meshes["Airframe/HighWingTrim"]
    part = assembly.group("Airframe/WingLights", "wing_hardware")
    for s, hand, nav in ((-1, "Left", "NavRed"), (1, "Right", "NavGreen")):
        p = np.array([s * 5.46629, 0.198, 0.786])
        n = s * X
        tip_lens(assembly, part, p, n, hand, nav)
    # Replace exactly the leading strips over the lamp bay with a transparent sheet.
    a = np.vstack(wing.points)
    f = np.vstack(wing.faces)
    q = a[f]
    x = q[:, :, 0].mean(1)
    selected = (x < -2.895) & (x > -3.225) & (q[:, :, 1].mean(1) > 0.399)
    used, remap = np.unique(f[selected], return_inverse=True)
    cover = assembly.group("Airframe/WingLights", "cabin_glass")("CoverGlass", "LandingLightCover")
    cover.add(a[used], remap, np.vstack(wing.normals)[used])
    wing.faces = [f[~selected]]
    part("AnodizedBlack").box((-3.06, 0.367, 0.751), (0.35, 0.026, 0.116), 0.014, 2)
    for x, name in ((-2.95, "LandingLight"), (-3.17, "TaxiLight")):
        p = np.array([x, 0.378, 0.752])
        part("Chrome").revolve(p, Y, [(0, 0.029), (0.021, 0.043), (0.024, 0.043)], 16)
        assembly.group("Airframe", "landing_light")("LandingLens", name).revolve(
            p, Y, [(0.022, 0.039), (0.026, 0.039), (0.032, 0.031), (0.034, 0.005)], 20
        )


def build(assembly):
    assembly.write()
    aerials(assembly)
    exterior.grab_handles(assembly, ((0.4677, 0.94265), (0.4535, 1.049)))
    boarding(assembly)
    airframe_hardware.pitot_probe(assembly, assembly.stage)
    airframe_hardware.fuel_vent_tube(assembly, assembly.stage)
    airframe_hardware.stall_warning(assembly, assembly.stage)
    ports(assembly, Cast(assembly.meshes["Airframe/HighWingTrim"], 2))
    lamps(assembly)
    tail_hinges(assembly)
    undercarriage.fork(assembly)
    undercarriage.wheel(assembly, "NoseWheel", "nose_wheel", 0)
    for side in (-1, 1):
        undercarriage.brakes(assembly, side)
        undercarriage.weathered_main(assembly, side)

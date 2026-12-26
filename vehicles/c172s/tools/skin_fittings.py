"""Re-seat the outside equipment on the new plating. No poses copied from a render."""

import json
from pathlib import Path

import numpy as np
import wings
import wing_data as wd
import wing_rows as layout
import wing_motion
import wing_survey as survey
import antennas
from airframe_map import map_point
import airframe_hardware
import exterior
import undercarriage

from surfaces import X, Y, Z, circle, unit, rounded, catmull_rom
from skin_mesh import Cast, Fasteners, grid, joint, patch, pierce, stud
from skin_foils import wing_control

from skin_receiver import dorsal_receiver
from stations import FIREWALL_Y, INCH, main_axle, STRUT_X, TIE_X, TIE_Y, TIE_Z


FIXTURES = json.loads(
    (Path(__file__).resolve().parents[1] / "design/fixture_features.json").read_text()
)


def fixture_xy(name):
    """Take a surveyed XY point or pattern back to the wing tooling chart once."""
    xy = .001 * np.array(FIXTURES[name]["xy_mm"])
    return survey.jig(np.concatenate((xy, np.zeros_like(xy[..., :1])), axis=-1))[..., :2]


def aerials(assembly):
    meshes = assembly.meshes
    part = assembly.group("Airframe", "cabin_exterior")
    hw = assembly.group("Airframe/AntennaHardware", "cabin_exterior")
    fin = Cast(meshes["Airframe/Fin"])
    cone = Cast(meshes["Airframe/TailCone"], 2)
    for side, label in ((1, "Right"), (-1, "Left")):
        antennas.navigation(part, hw, fin, side, label, station_map=map_point)
    antennas.dorsal_elt(part, hw, cone)
    antennas.belly_antennas(part, hw, exterior.Skin(assembly.stage, ["GearStruts", "TailCone"], 2))
    p = np.array([0, -5.367, 1.4508])
    hw("HardRubber").revolve(p, Z, [(-0.05, 0.032), (-0.038, 0.032), (-0.036, 0.028)], 24)
    part("WhitePaint", "BeaconFoot").revolve(
        p, Z, [(-0.082, 0.036), (-0.044, 0.035), (-0.039, 0.032)], 20
    )
    # Smoked upper ferrule and thin lower retaining band around the
    # clear lens. The light channel owns only the lens between them.
    hw("BrakeSteel", "BeaconFerrule").revolve(
        p, Z, [(-.015, .032), (-.010, .0345), (-.005, .034), (-.001, .030)], 24
    )
    hw("BrakeSteel", "BeaconRing").revolve(
        p, Z, [(-.039, .034), (-.032, .0347), (-.030, .033)], 24
    )
    assembly.group("Airframe", "beacon_light")("LensClear", "BeaconLight").revolve(
        p, Z, [(-0.04, 0.030), (-0.032, 0.034), (-0.013, 0.034), (-0.005, 0.031), (0, 0.017)], 24
    )


def supports(assembly, side, hand, wing):
    """Teardrop strut, flared cuffs and a stepped spring cover in the axle frame."""
    # The lower flange stays seated on the belly. Centre the neck on the
    # strut line from 0435 and 0458, extending through the upper socket.
    root = np.array([0.522 * side, 0.537, -0.453])
    tip = wing.point((2.5349 * side, .218), -1)
    direction = unit(tip - root)
    strut = assembly.group("Airframe", "wing_strut")("WhitePaint", "LiftStrut" + hand)
    c, s = circle(20)
    section = np.stack((.0570 * c, .0205 * s * (1 + 0.34 * c)), 1)
    upper_cuff(assembly, wing, tip, direction, section)
    strut_shoe(strut, side, root, direction, section)
    end = np.array(main_axle(side)) - side * 0.132 * X
    spring = assembly.group("Airframe", "spring_" + hand.lower())("WhitePaint", "MainGearLeg" + hand)
    assembly.origins["Airframe/MainGearLeg" + hand] = end
    center = np.array([side * 0.470, -0.444, -0.540])
    rings = []
    # The outboard cuff and the brake stay in the axle frame measured
    # in 0430. Blend the inboard spring into that section above the cuff.
    outer = np.array([side * .486, -.418, -.518])
    lap_shift = .0138 * (end - outer) - .001 * Y
    # Both springs share the same rolled joint. The port drawing sets its pitch.
    shift = .001 * FIXTURES["cuff"]["inboard_mm"]
    lap_shift += shift * (outer - end) / abs(outer[0] - end[0])
    for t, w, h in [
        (-0.029, 0.226, 0.127),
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
        # Both flanks in 0435 and 0458 trail the root-to-axle chord.
        # Return to the measured cuff ahead of the outboard fasteners.
        aft += np.interp(t, [0, .16, .5, .69, .82], [0, .008, .010, .005, 0])
        rings.append(
            (end - center - np.interp(t, [.50, .69, .82], [0, .55, 1]) * (outer - center)) * (t - 1)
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
        section=section * [1.106, 2.032],
    )
    travel = end - center
    axle_cuff(assembly, side, hand, end, end - outer, spring, lap_shift)
    if side == -1:
        # Small cast step on the port leg only. Move it with the spring.
        pad = center + .511 * travel + np.array(FIXTURES["boarding_mm"])*.001 - end
        name = "BoardingTread"
        tread = assembly.group("Airframe", "spring_left")("Enamel", name)
        assembly.origins["Airframe/" + name] = end
        tread.box(pad, (.058, .011, .084), .012, 3, (X, Z, -Y), .001)
        tread.bar(pad - .09 * Z, pad, .015, 12)
        for x in (-.016, 0, .016):
            for y in np.linspace(-.029, .029, 5):
                stud(tread, pad + x * X + y * Y + .005 * Z, Z, .003)


def fresh_air_scoop(base, group, side):
    """Recessed D mouth with a short returned lip, outboard of each root cap."""
    # Work on the forward tangent. Take the skin height from the same
    # span station so the thin lip meets the rolled edge on either side.
    wing = Cast(base, 1)
    sx = side * wd.root.scoop_x
    arc = np.linspace(0, np.pi, 15)
    shape = np.array([(.021, .005), (.020, .009), (.017, .010),
                      (-.017, .010), (-.020, .009), (-.021, .005),
                      *zip(-.021*np.cos(arc), -.016*np.sin(arc))])

    def rim(scale, height):
        return np.array([wing.point((wd.root.scoop_z + z*scale, sx + x*scale), 1) + height*Y
                         for x, z in shape])[::-1]

    lip = rim(1.14, 0)
    pierce(base, (wd.root.scoop_z, sx), np.array([.020, .026]), 1, 1, lip,
           window=lambda tri: tri[:, :, 1].min(1) > .31)
    throat = rim(.96, -.001)
    grid(group("Enamel", "ScoopLip"), [lip, rim(1.04, .001), throat], wrap=True)
    mouth = group("InletDark", "ScoopMouth")
    back = rim(.86, -.021)
    grid(mouth, [throat, back], wrap=True)
    mouth.cap(back)


def upper_cuff(assembly, wing, tip, direction, section):
    """Blend the strut into a broad flanged boot following the lower wing skin."""
    part = assembly.group("Airframe/WingServices", "wing_hardware")
    along = unit(Y - direction * direction[1])
    across = unit(np.cross(direction, along))
    rim = np.outer(section[:, 0], along) + np.outer(section[:, 1], across)
    # Orient the flange with the same winding on both halves of the wing.
    c, s = circle(len(rim))
    rx, ry = wd.spars.cuff_radii
    uv = tip[:2] + np.column_stack((-rx * s, ry * c))
    edge = np.array([wing.point(q, -1) for q in uv])
    rings = [tip - d * direction + k * rim for d, k in
             ((.246, 1.009), (.242, 1.088), (.191, 1.14), (.144, 1.23))]
    neck = tip - .068 * direction + rim * 1.32
    for u in (.26, .52, .77, .94):
        rings.append((1-u)**2 * rings[3] + 2*u*(1-u)*neck + u*u*(edge - .003*Z))
    rings.extend([edge - .0025 * Z, edge + .002 * Z])
    part("Enamel", "StrutFairing").loft(rings)
    # A fore-aft bore through the lug on the low, forward face of the boot.
    # The tongue terminates at the upper rim, leaving the eye open.
    eye = np.array([np.copysign(TIE_X, tip[0]), TIE_Y, TIE_Z])
    part("Forging").bar(eye + .021 * Z, eye + .074 * Z, .014, 12, .021)
    part("Brushed").revolve(
        eye, Y, [(-.008, .018), (-.008, .024), (-.005, .027), (.005, .027),
                 (.008, .024), (.008, .018), (.005, .016), (-.005, .016)], 20, True
    )
    for q in uv[[1, 4, 7, 9, 11, 14, 17, 19]]:
        p, n = wing.seat(.07 * tip[:2] + .93 * q, -1)
        stud(part("Fasteners", "CuffScrews"), p + .003 * n, n, .0034)


def strut_shoe(strut, side, root, direction, section):
    """Roll the lower strut shoe onto the local belly tangent."""
    from skin_body import bottom

    c, s = circle(len(section))
    along = unit(Y - direction * direction[1])
    across = unit(np.cross(direction, along))
    rim = np.outer(section[:, 0], along) + np.outer(section[:, 1], across)
    rings = []
    for h, k in [(-.006, 1), (.001, 1), (.004, .965)]:
        points = []
        for y, z in zip(.544 + .110 * c * k, -.480 + side * .049 * s * k):
            keel = bottom(y)
            x = np.interp(z, keel[:, 2], keel[:, 0])
            points.append([(x + h) * side, y, z])
        rings.append(np.array(points))
    throat = root + .066 * direction
    rings.append(.50 * rings[-1] + .50 * (throat + 1.08 * rim))
    rings.extend(throat + h * direction + k * rim for h, k in
                 [(0, 1.08), (.014, 1.025), (.019, .99)])
    strut.loft(rings)


def lift_struts(assembly):
    """Join the socket centres on the finished wing and carry each sleeve along that line."""
    wing = Cast(assembly.meshes["Airframe/HighWingTrim"], 2)
    c, s = circle(20)
    section = np.stack((.0570 * c, .0205 * s * (1 + .34 * c)), 1)
    # The tube continues inside the socket so its thin trailing lip also seats.
    t = np.linspace(-.020, 1.007, 17)
    for side, hand in ((-1, "Left"), (1, "Right")):
        root = np.array([side * .536, .415, -.431])
        tip = wing.point((side * 2.535, .231), -1)
        strut = assembly.meshes["Airframe/LiftStrut" + hand]
        strut.sweep(root + np.outer(t, tip - root), .98 + .04 * t, Y, section=section)
        fuel_step(assembly, side, unit(tip - root), root, section)
        # Two fasteners at the broad end of the spring fairing. The
        # leg is in axle coordinates and the surrounding boot is not.
        name = "Airframe/MainGearLeg" + hand
        origin = assembly.origins[name]
        leg = Cast(assembly.meshes[name])
        boot = Cast(assembly.meshes["Airframe/ExteriorHardware/Enamel"])
        heads = assembly.group("Airframe/ExteriorHardware","gear_struts")("Fasteners","LegBolts")
        for yz in ((-.535,-.513),(-.402,-.520)):
            point, normal = leg.seat(yz-origin[1:],side)
            point += origin
            cap, n = boot.seat(yz,side)
            if side*(cap[0]-point[0]) > 0:
                point, normal = cap,n
            stud(heads,point,normal,.0037)


def fuel_step(assembly, side, direction, root, section):
    """Moulded saddle and outboard clamp referenced to distance up the strut in 0435 and 0458."""
    shoe = assembly.group("Airframe/ExteriorHardware", "wing_strut")
    norm = unit(np.cross(direction, Y)) * side
    across = unit(np.cross(norm, direction))
    axes = direction, norm, -across
    steps = FIXTURES["steps"]
    hand = int(side > 0)
    station = .001 * steps["along_mm"][hand]
    center = root + station * direction
    # A white sleeve closely follows the teardrop and flares under the pad.
    shoe("Enamel").sweep(
        center + np.outer([-.085, -.078, -.064, .059, .072, .081], direction),
        [1.01, 1.058, 1.084, 1.084, 1.055, 1.014], Y, section=section,
    )
    for end in (-.073, .073):
        shoe("Brushed").sweep(center + np.outer([end - .004, end + .004], direction),
                              1.093, Y, section=section)
    p = center + .021 * norm + .001 * steps["across_mm"][hand] * side * across
    shoe("Enamel").box(p, (.144, .010, .065), .009, 3, axes, .002)
    shoe("RunwayDust").box(p + .0057 * norm, (.098, .002, .049), .009, 4, axes)
    # The dark non-slip insert wears through to the metal at the
    # outboard corners and in a small patch at the heel.
    for i, (x, y, width) in enumerate(((-35, 19, 8), (-30, 15, 4), (42, -20, 7),
                                       (47, 16, 4), (-39, -13, 5), (-21, 17, 3))):
        spot = p + .00678 * norm + .001 * (x * direction + y * across)
        shoe("Brushed").box(spot, (width * .001, .0004, .002 + .0007 * (i % 3)),
                            .0008, 2, (direction, norm, -across))
    shoe("Enamel").box(p - .073 * direction + .006 * norm,
                       (.011, .018, .063), .005, 3, axes, .002)
    for t in (-.056, .060):
        for u in (-.021, .021):
            stud(shoe("Fasteners"), p + t * direction + u * across + .005 * norm, norm, .0027)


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
    pattern = ((.0774, .0140), (.0796, -.0310), (.0844, -.0646))
    if side < 0:
        pattern = .001 * np.array(FIXTURES["cuff"]["left_xy_mm"])
    for x, y in pattern:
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


def door_latch(part, door, side, marks):
    """Flush latch pans and the separate port lock barrel, 0435 and 0458."""
    n = side * X
    axes = (-side * Y, n, Z)
    # The latch pan and key barrel move with the outer panel.
    p = door.point(marks["pan.0"], side, .0008)
    part("Enamel").box(p, (0.176, 0.004, 0.047), 0.008, 4, axes, 0.001)
    part("DoorSeal").box(p + 0.0007 * n, (0.165, 0.005, 0.039), 0.006, 4, axes)
    q = door.point(marks["handle.0"], side, 0.004)
    part("Brushed").bar(q + 0.013 * Z, q - 0.007 * Z, 0.009, 16)
    part("Brushed").box(q + 0.005 * n, (0.016, 0.017, 0.050), 0.004, 4, axes, 0.001)
    lever = [q + a * n + b * Z for a, b in (
        (0.010, 0.013), (0.016, 0.011), (0.023, 0.001), (0.028, -0.029), (0.026, -0.045)
    )]
    part("Chrome").sweep(catmull_rom(lever, 4), 1, Y, section=rounded(0.010, 0.006, 0.002, 4))
    if side < 0:
        part("Enamel").box(p + 0.023 * Y + 0.004 * n, (0.114, 0.0028, 0.031),
                           0.004, 3, axes, 0.0008)
        lock = door.point(marks["lock.0"], side)
        part("Brushed").revolve(lock, n, [
            (-0.002, 0.013), (0.002, 0.013), (0.005, 0.011), (0.006, 0.009)
        ], 24)
        shaft = lock + 0.006 * n
        part("Oxide").bar(shaft - 0.005 * Y, shaft + 0.005 * Y, 0.0015)
        part("Chrome").revolve(shaft, n, [(-.001, .008), (.001, .008),
                                           (.001, .006), (-.001, .006)], 20, True)
        # Recess at the upper left corner of the enamel pull.
        corner = p + .051 * Y + .005 * n + .019 * Z
        part("Enamel").box(corner, (.049, .003, .020), .005, 4, axes)
        part("Chrome").bar(corner - .012 * Y, corner - .021 * Y, .004, 12)
    for i in range(10):
        stud(part("Fasteners"), *door.seat(marks[f"latch.{i}"], side), .0028)


def refuelling_plate(hw, wall, side, marks):
    """Thin folded tread, with the inboard flange seated on the curved cheek."""
    n = side * X
    metal = hw("WhitePaint")
    front, aft = (wall.point(marks[f"step.{i}"], side) for i in (1, 2))
    width, tilt = (.063, -.10) if side < 0 else (.068, .036)
    fore = unit(front - aft)
    outer = n + tilt * Z
    across = unit(outer - np.dot(outer, fore) * fore)
    up = side * unit(np.cross(across, fore))
    axes = side * across, up, -fore
    # Return the inner flange down the skin, leaving the tread rigid.
    lip = np.linspace(aft, front, 9)
    edge = np.array([wall.point(p[1:], side) for p in lip])
    mid = (front + aft + width * across) / 2
    length = np.linalg.norm(front - aft)
    metal.box(mid - .003 * across, (width + .006, .0027, length), .006, 3, axes, .0006)
    fold = [edge - .002*n, edge + .002*n, edge + .004*n - .003*Z]
    for depth in (.018, .039):
        fold.append(np.array([wall.point((p[1], p[2] - depth), side) for p in lip]) + .002*n)
    grid(metal, fold, side > 0)
    for i in (1, 7):
        stud(hw("Fasteners"), fold[-1][i] + .009 * Z, n, .0036)
    # A ragged black centre strip survives between patches of worn yellow grip.
    hw("GripPrimer").box(mid + .0015 * up, (width - .004, .0008, length - .006), .005, 3, axes)
    ends = np.array([[-58, -19, 19], [-49, -24, 4], [-41, -22, 9], [-30, -13, 12],
                     [-25, -11, 5], [-17, -6, 10], [-9, -14, 6], [-3, -17, 12],
                     [5, -9, 19], [18, -3, 20], [27, -6, 27], [36, -15, 19],
                     [50, -16, 16], [57, -7, 11]]) * .001
    path = mid + .0022 * up + np.outer(ends[:, 0], fore)
    grid(hw("RunwayDust"), [path + np.outer(x, across) for x in ends[:, 1:].T], side > 0)
    for i, (x, y) in enumerate(((13, 18), (17, 27), (-17, 33), (-11, -44), (6, -49), (-2, 4))):
        spot = mid + .00235 * up + .001 * (x * across + y * fore)
        hw("GripPrimer").box(spot, (.005 + .002 * (i % 3), .0004, .008), .002, 2, axes)


def boarding(assembly):
    hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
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
    # Behind the rolled return. Align the bed with the local sheet
    # tangent so that the long guide does not disappear into the skin.
    hw("Oxide", "SlotReturn").box(
        p - .0256 * Y + .004 * Z, (.150, .002, .015), .002, 3
    )
    guide = None
    width, length = .0145, .053
    if 0 < x < 1.2:
        bed = FIXTURES["guide_bed"]
        width, length = .001 * bed["width_mm"], .001 * bed["length_mm"]
        p = wing.point(fixture_xy("guide_bed"), -1)
        guide = iter(fixture_xy("guide_right"))
    along = unit(wing.point(p[:2]+[0,.026], -1)-p)
    across = unit(wing.point(p[:2]+[.008,0], -1)-p)
    n = unit(np.cross(across, along))
    axes = (np.cross(along, n), along, n)
    hw("Oxide", "TrackBed").box(p-.002*n, (width, length, .0028), .001, 3, axes)
    hw("Forging", "Runner").box(p-.0039*n, (width-.0028, length-.001, .0016), .00055, 2, axes)
    for sign in (-1, 1):
        u = p + (width - .0014) * .5 * sign * axes[0]
        hw("Enamel", "Guide").box(u-.0028*n, (.0014, length, .004), .00048, 2, axes)
        for dx, dy in ((.0127, .005), (.0127, .048), (.0127, .083)):
            xy = next(guide) if guide is not None else (x + sign * dx, y + dy)
            heads.head(*wing.seat(xy, -1))
    hw("Forging", "GuideStop").box(p+.5*length*along-.0028*n, (width-.0015, .002, .004), .0007, 2, axes)
    wing_motion.linkage(hw,x,True)


def sump(hw, wing, heads, s):
    """Lower spar splice, unequal button pitches and the drain surround in 0431."""
    from skin_rivets import lap

    # Millimetres along the lower skin. The two short doublets have
    # noticeably wider heads than the adjacent middle row.
    measured = iter(fixture_xy("sump_left")) if s < 0 else None
    for first, last, count, radius in (
        ((757.36, -489.09), (883.11, -488.46), 6, 2.10),
        ((896.24, -489.05), (904.4, -488.8), 2, 2.46),
        ((918.65, -489.13), (926.0, -489.12), 2, 2.48),
        ((948.9, -487.66), (948.9, -487.66), 1, 2.16),
        ((804.8, -472.99), (814.76, -473.91), 2, 1.97),
        ((832.72, -473.96), (850.77, -474.00), 2, 1.69),
        ((868.50, -473.75), (887.05, -473.6), 2, 1.69),
        ((905.7, -473.39), (905.7, -473.39), 1, 1.69),
        ((924.9, -473.68), (946.96, -474.0), 2, 2.05),
        ((812.35, -445.13), (834.56, -444.49), 2, 2.46),
        ((857.9, -444.5), (857.9, -444.5), 1, 2.46),
        ((789.0, -422.6), (799.89, -457.16), 3, 2.35),
        ((865.5, -435.27), (865.5, -435.27), 1, 2.22),
        ((924.6, -454.9), (924.6, -454.9), 1, 2.32),
    ):
        for x, y in np.linspace(first, last, count):
            xy = next(measured) if measured is not None else (s * .001 * x, .001 * y)
            heads.head(*wing.seat(xy, -1), radius * .001)
    panel = hw("Seam", "SparSeam")
    if s < 0:
        lap(panel, wing, -1, fixture_xy("lap_start"), fixture_xy("lap_end"), .48)
        drain = fixture_xy("drain")
    else:
        lap(panel, wing, -1, (.7833, -.5194), (.9553, -.5194), .48)
        drain = layout.jig_xy(next(r for r in layout.records(s, -1, ("drain",)) if r.id == "D3"), s)
    p, n = wing.seat(drain, -1)
    hw("Chrome", "SumpBase").revolve(p, n, [
        (-.002, .009), (.0008, .009), (.0024, .008), (.0026, .006),
        (.001, .0055), (-.001, .0055),
    ], 32, True)
    hw("Brass", "DrainBody").revolve(p, n, [
        (0, .0057), (.005, .0057), (.0052, .0033), (.002, .0031),
    ], 6, True)
    hw("Oxide", "DrainBore").bar(p + .001 * n, p + .003 * n, .0032, 16)
    # The cross-head beside the lap in 0431 is 4.56 mm across the rim.
    cross = fixture_xy("cross") if s < 0 else (.87228, -.49750)
    stud(hw("Fasteners"), *wing.seat(cross, -1), .00228, recessed=True)
    if s < 0:
        for name in ("drain_a", "drain_b"):
            stud(hw("Fasteners"), *wing.seat(fixture_xy(name), -1), .0019, recessed=True)
        for xy in fixture_xy("corner_studs"):
            stud(hw("Fasteners"), *wing.seat(xy, -1), .00235, recessed=True)
        # Only the exposed corner is visible between the splice and the root return.
        edge = fixture_xy("corner_lap")
        for start, stop in zip(edge, edge[1:]):
            lap(panel, wing, -1, start, stop, .24)
    vent = fixture_xy("vent") if s < 0 else (.9137, -.5334)
    p, n = wing.seat(vent, -1)
    hw("Brushed", "Vent").revolve(p, n, [
        (-.002, .0049), (.027, .0049), (.027, .0042), (-.002, .0042)
    ], 20, True)
    hw("Oxide", "VentBore").bar(p, p + .004 * n, .0043, 20)


def ports(assembly, wing):
    hw = assembly.group("Airframe/WingServices", "wing_hardware")
    base = assembly.meshes["Airframe/HighWingTrim"]
    skin = Cast(base, 2)
    covers = [(uv, r) for row, uv, r in layout.circles(-1) if row.side == "L"]
    wings.pitot_ports(base, skin, hw, covers, survey.jig([*wd.survey.pitot_xy, 0])[:2])
    # Recessed push fitting between the inspection covers.
    push, n = skin.seat(fixture_xy("push"), -1)
    hw("Brushed").revolve(push, n, [(-0.001, 0.010), (0.001, 0.011), (0.003, 0.008)], 24)
    hw("Heat").bar(push, push + 0.0035 * n, 0.006, 20)
    hw("Brass").bar(push, push + 0.005 * n, 0.0025, 12)
    a, b = circle(36)
    for s, hand in ((-1, "Left"), (1, "Right")):
        supports(assembly, s, hand, wing)
        heads = Fasteners(assembly.group("Airframe/Rivets", "wing_hardware")("Rivet", "Spar" + hand))
        sump(hw, wing, heads, s)
        fresh_air_scoop(base, hw, s)
        for row, uv, radius in layout.circles(s):
            if row.side=="L":
                continue
            rings = [np.array([skin.point(uv+r*q,-1) for q in np.stack((a,b),1)])
                     for r in (radius,radius-.002)]

            pierce(base,uv,radius+.004,2,-1,rings[0])
            joint(hw("Seam"), *rings, -Z)
            hw("Enamel").cap(rings[1][::-1])
            for i in (9,21,33):
                stud(hw("Fasteners"), skin.point(uv+(radius-.013)*np.array([a[i],b[i]]),-1),-Z,.0052)
        for row in layout.records(s,-1,('drain',)):
            if row.id=='D3':
                continue
            p,n = skin.seat(layout.jig_xy(row,s),-1)
            hw("Chrome", "DrainLip").revolve(p,n,[
                (-.002,.009),(.001,.009),(.0024,.008),(.0025,.0061),(.001,.0054),(-.0005,.0054)
            ],12,True)
            hw("Oxide","DrainBore").bar(p,p+.0012*n,.0055,16)
            hw("Brass","DrainStem").bar(p,p+.005*n,.0022,8)
        cap, axis = skin.seat(layout.jig_xy(next(layout.records(s,1,("cap",))),s),1)
        hw("Chrome", "CapBezel").revolve(cap, axis, [
            (-.003, .053), (.0012, .053), (.0021, .051), (.0019, .045),
            (-.001, .044),
        ], 36, True)
        hw("Brushed").bar(cap - 0.005 * axis, cap + 0.001 * axis, 0.051, 36)
        hw("Heat").revolve(cap, axis, [(0, 0.043), (0.0016, 0.043), (0.002, 0.039)], 32)
        hw("Brushed").bar(cap + 0.001 * axis, cap + 0.0027 * axis, 0.037, 32)
        x_axis = unit(np.cross(Y, axis))
        hw("Oxide").box(cap + .0047 * axis, (.015, .060, .005), .002, 3,
                        (x_axis, np.cross(axis, x_axis), axis))
        for x in wd.HINGES["Flap"] + wd.HINGES["Aileron"]:
            y = wing_control(x, x < wd.BREAK)[4] + wd.spars.rear_overlap
            p = wing.point((s * x, y), -1)
            if x < wd.BREAK:
                track(hw, wing, heads, s * x, y - wd.spars.rear_overlap)
                continue
            along = unit(wing.point(p[:2]+[0,.073],-1)-p)
            across = unit(wing.point(p[:2]+[s*.014,0],-1)-p)*s
            n = unit(np.cross(across,along))
            shoe = p+.033*along-.010*n
            hw("Enamel","BearingShoe").box(shoe,(.027,.081,.018),.008,2,
                                             (np.cross(along,n),along,n))
            hw("Forging","BearingStem").bar(shoe+.031*along,shoe-.043*along,.006,8)
            wing_motion.linkage(hw,s*x,False)
        center = np.array(wd.sockets.rod_mm[0])*.001*[s,1,1]
        hw("Chrome","Pushrod").bar(*survey.jig([center+.066*Y,center-.043*Y]),.004,12)


def clevis_seat(hw, moving, p, q, station):
    """Painted spar face, bearing, pivot bolt and paired thin cheeks in 0474–77."""
    from skin_foils import socket_rim, socket_setback

    fixed = hw("Forging")
    # The web and its feet use the pin datum. The slot sides are
    # folded ribs on the moving member (MM hinge access, 0474/76/77).
    fixed.box(p + .038 * Y, (.043, .007, .041), .002, 3)
    hanger = hw("Brushed", "PocketHanger")
    hanger.box(p + .016 * Y, (.0032, .040, .018), .0012, 3)
    hanger.bar(p - .0017 * X, p + .0017 * X, .0098, 18)
    # Rolled hinge sockets show their dark internal webs in 0474–0477.
    offset, width, height = socket_rim(station)
    lip = q + np.sign(q[0]) * offset * X
    span = width - .002
    setback = socket_setback(station)
    for sign in (-1, 1):
        rib = lip + sign * (span/2 - .0012) * X
        # The two pressed cheeks taper from the hem into the forward
        # opening. Surveyed inner faces at the front of each closing rib.
        web = moving("Forging", "ClosingRibs")
        start = len(web.points)
        web.box(rib - .001*Y, (.0018, .027, .043), .0006, 2)
        front = ((.00145, .0472) if station > 1 else
                 (.0028, .0422) if station > .65 else (-.00345, .04325))
        face = q[0] + np.sign(q[0])*front[0] + sign*(front[1]/2 + .0009)
        slope = (face - rib[0]) / .027
        for points, normals in zip(web.points[start:], web.normals[start:]):
            points[:, 0] += slope * (points[:, 1] + .0145)
            normals[:, 1] -= normals[:, 0] * slope
            normals[:] = unit(normals)
    floor = lip - .019 * Z + (.026 - setback) * .5 * Y
    moving("Oxide", "SocketFloor").box(floor, (span, .018 + setback, .002), .00065, 2)
    moving("Oxide", "SocketWeb").box(lip - (setback - .004) * Y, (span, .002, .056), .0007, 2)
    # The folded forward edge of the pressed skin covers the base of the
    # clevis. A narrow rolled hem continues across the adjoining nose.
    edge = moving("Enamel", "SocketHem")
    edge.box(lip - (setback + .0018) * Y + height * Z, (span + .002, .006, .002), .0007, 2)
    if station > 1:
        # Rolled end of the pressed tube and the dark recess behind the
        # vertical balance gap. Both belong to the rotating side.
        sign = np.sign(q[0])
        tube = lip - (width/2 + .0005) * sign * X
        moving("Enamel", "TubeEnd").revolve(tube, sign * X, [
            (-.003, .0317), (.0002, .0317), (.001, .0302), (.001, .027),
            (-.003, .027)], 24, True)
        moving("Oxide", "TipWell").box(q + .035 * sign * X - .008 * Z,
                                        (.006, .045, .022), .002, 3)
        hw("Enamel", "TipReturn").box(p + .022 * Y + .033 * Z, (.048, .004, .005), .001, 3)
    for side in (-1, 1):
        foot = p + 0.012 * side * X + 0.0345 * Y + 0.008 * Z
        hw("Fasteners").bar(foot, foot - 0.0018 * Y, 0.0038, 6)
        jaw = q + side * 0.004 * X
        moving("Forging", "Clevis").box(
            jaw - 0.011 * Y, (0.002, 0.038, 0.017), 0.0009, 3
        )
        moving("Brushed", "Bushing").bar(jaw - 0.0016 * X, jaw + 0.0016 * X, 0.008, 24)
    for side in (-1, 1):
        mount = q + .012 * side * X - (setback - .007) * Y + .010 * Z
        moving("Forging", "SocketHeel").box(mount, (.012, .007, .022), .001, 2)
        moving("BrakeSteel", "HeelBolts").bar(mount + .011 * Z, mount + .013 * Z, .0022, 10)
    hw("BrakeSteel").bar(p - 0.012 * X, p + 0.011 * X, 0.0042, 20)
    hw("Fasteners").bar(p - 0.010 * X, p - 0.006 * X, 0.0067, 6)
    hw("Brushed").bar(p + 0.006 * X, p + 0.009 * X, 0.0068, 6)
    if station > 1:
        pin = p + 0.011 * X
        hw("Brushed").sweep([pin - 0.006 * Z, pin + 0.006 * Z,
                             pin + 0.005 * X + 0.008 * Z], 0.00075, Y, 8)


def tail_root_covers(assembly):
    """Seat the forward rubber and upper fairings on the finished weld (MM 55-10-00)."""
    meshes = assembly.meshes
    cone = meshes["Airframe/TailCone"]
    plane = meshes["Airframe/Stabilizer"]
    fin = Cast(meshes["Airframe/Fin"])
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    # Use the shared rim, including the lower tangent, rather than the
    # full section of an arbitrary rib projected across the tapered cone.
    def vertices(mesh):
        return set(map(tuple, np.vstack(mesh.points).round(6)))

    rim = np.array(sorted(vertices(plane) & vertices(cone)))
    fixed = Cast(plane, 2)
    wall = Cast(cone)
    for side in (-1, 1):
        section = rim[side*rim[:, 0] > 0]
        nose = section[section[:, 1] > -4.18]
        angle = np.arctan2(nose[:, 2]-.308, nose[:, 1]+4.22)
        nose = nose[np.argsort(angle)]
        distance = np.r_[0, np.cumsum(np.linalg.norm(np.diff(nose, axis=0), axis=1))]
        # Sample both flanks from the actual tangent. Keep the spacing
        # tight through the bend and let it grow on the straight returns.
        tip = distance[nose[:, 1].argmax()]
        t = np.linspace(0, 1, 23)
        t = t*(.36+.64*t)
        stations = tip + np.r_[-tip*t[:0:-1], (distance[-1]-tip)*t]
        path = np.stack([np.interp(stations, distance, q) for q in nose.T], 1)
        rubber = .004 + .004*_nose_weight(path[:, 1])
        hw("DoorSeal", "RootGasket").sweep(path + .002*side*X, rubber, X, 9)
        hw("WhitePaint", "RootFlange").sweep(path + .008*side*X, .0018, X, 7)
        dorsal_saddle(hw, side, section, fixed, wall, fin)


def _nose_weight(y):
    return np.clip((y+4.18)/.105, 0., 1.)


def dorsal_saddle(hw, side, section, fixed, wall, fin):
    """Fold the two bolted fairings over the cone onto the exposed upper skin."""
    upper = section[section[:, 2] > .322]
    ys, widths = upper[upper[:, 1].argsort(), :2].T[::-1]
    rows = []
    for y in np.linspace(-4.12, -4.716, 30):
        # Carry the lip past the narrowing cone onto the inboard rib.
        x = max(.098, abs(np.interp(y, ys, widths)) + .026)
        foot = fixed.point((side*x, y), 1)
        edge = []
        for z in np.linspace(.515, foot[2]+.0013, 24):
            width = 0
            for skin in (fin, wall):
                try:
                    width = max(width, side*skin.point((y, z), side)[0])
                except ValueError:
                    pass  # Above the cone or below the fin.
            edge.append([max(.029, width) + .0018, y, z])
        edge = np.array(edge)
        # Roll the last few millimetres outboard into a flat return.
        edge[-1, 0] = x
        for _ in range(4):
            mid = edge[1:-1, 0]
            mid[:] = np.maximum(mid, (edge[:-2, 0]+2*mid+edge[2:, 0])*.25)
        edge = np.vstack((edge, [x+.007, y, foot[2]+.0008]))
        rows.append(edge*[side, 1, 1])
    q = np.array(rows)
    grid(hw("Enamel", "FinShoe"), q[:18], side > 0)
    grid(hw("Enamel", "Saddle"), q[17:], side > 0)
    hw("Seam", "ShoeSeam").sweep(q[:, 0], .0011, X, 6)
    hw("DoorSeal", "SaddleSeat").sweep(q[:, -1]-.001*Z, .0019, Z, 6)
    hw("LapEdge", "ShoeSeamEdge").sweep(q[0], .0012, Y, 6)
    hw("Enamel", "ShoeFold").sweep(q[0]-.002*Y, .0015, Y, 6)
    for p in q[0, [2, 13, 22]]:
        stud(hw("Fasteners", "ShoeBolts"), p, side*X, .005)
    for p in q[2::6, 1]:
        stud(hw("Fasteners", "SaddleScrews"), p, side*X, .004)
    for p in q[4::6, -2]:
        stud(hw("Fasteners", "SaddleScrews"), p, Z, .0037)
    stud(hw("Oxide", "SaddleScrewsDark"), q[-1, -3], side*X, .0054)


def root_sheet(moving, skin, pressed, side):
    """Short inboard bead, clipped doubler and two lines of fasteners in 0450–51."""
    from skin_foils import inner_edge

    # Two pressings end against the diagonal cut. Each crown dies into
    # the flat before its shoulder would pass through the edge of the skin.
    for face in (-1, 1):
        for start, end, length in ((.090, .098, .071), (.123, .164, .239)):
            sections = []
            for aft, h in ((.020, 0), (.030, .0021), (length-.023, .0023),
                           (length-.010, .0021), (length, 0)):
                x = start + (end - start) * aft / length
                sections.append([
                    skin.point((side * (x + dx), -aft), face, h * k - .00008)
                    for dx, k in ((-.005, 0), (-.002, .87), (0, 1), (.002, .87), (.005, 0))
                ])
            grid(moving("Enamel", "RootBead"), sections, side * face > 0)
        for x in (.104, .139):
            pressed.head(*skin.seat((side * x, -.037), face))
        for aft in np.arange(.105, .526, .072):
            pressed.head(*skin.seat((side * (inner_edge(aft) + .008), -aft), face))
        for x in (.153, .182, .234, .265):
            pressed.head(*skin.seat((side * x, -.102), face))

    # A separate rolled nose meets the top sheet in a thin straight lap.
    lap = moving("LapEdge", "InboardSeam")
    grid(lap, [[skin.point((side * x, y), 1, .00026) for x in np.linspace(.081, .471, 166)]
               for y in (-.020, -.0192)], side < 0)


def lower_cross_pin(moving, side):
    """The lower white sleeve in 0450 spans the fork below the main bearing."""
    # With the elevator down the centre lies 56 mm aft and 54 mm below
    # the pivot. Build in hinge coordinates so the pin follows the root.
    axis = side * X
    arm = -.072 * Y - .030 * Z
    pin = arm + .056 * axis
    lug = moving("Enamel", "RootLug")
    lug.bar(.064 * axis, pin + .008 * axis, .010, 14)
    lug.bar(.093 * axis, pin + .049 * axis, .010, 14)
    moving("Enamel", "RootSleeve").bar(pin, arm + .124 * axis, .017, 22)
    moving("Enamel", "RootCollar").bar(pin, pin + .008 * axis, .019, 20)


def elevator_root(assembly, hw, moving, s):
    """End the moving tube at the fixed bearing ahead of the swept rudder nose."""
    from skin_foils import ELEV

    p = ELEV + .052 * s * X
    hw("Enamel", "RootSeat").bar(
        ELEV + .025 * s * X + .025 * Y, p + .007 * Y, .035, 26
    )
    hw("Oxide", "RootBush").bar(p, p + s * .005 * X, .026, 26)
    hw("Enamel", "RootSleeve").bar(p + s * .005 * X, p + s * .013 * X, .022, 26)
    moving("Enamel", "TorqueTube").bar(s * .053 * X, s * .135 * X, .0175, 28)
    # The yoke below the white sleeve sits in a shadowed recess
    # between the cheeks of the cone.
    shield = ELEV + .031 * s * X - .049 * Z
    hw("Oxide", "BearingShield").box(shield, (.016, .074, .097), .006, 3)
    for end in (.064, .092):
        moving("Enamel", "RootRing").bar(s * end * X, s * (end + .009) * X, .020, 28)
    # The exposed fork is on the fixed side, below the root bearing.
    end = ELEV + .050 * s * X - .066 * Z - .002 * Y
    hw("Enamel", "RootLink").bar(end + .091 * Y - .025 * Z, end, .007, 18)
    # The visible short collar in 0450 is painted. Set the pin into
    # a recessed fork instead of leaving it hanging in the slot.
    hw("Enamel", "RootSleeve").bar(end - .007 * X, end + .007 * X, .012, 18)
    hw("BrakeSteel", "RootPivot").bar(end - .009 * X, end + .009 * X, .009, 18)
    stud(hw("Fasteners", "RootBolts"), end + s * .009 * X, s * X, .005)


def nose_pressing(x, side):
    """Local XY on the upper elevator. The edge changes pitch at the three bearings."""
    # 0474 at the port horn, 0476 and 0477 at the two starboard recesses.
    heads = {
        -1.410: (-1.404, -.0275), .620: (.6277, -.0274), .702: (.7028, -.0308),
        .726: (.7296, -.0296), .892: (.8935, -.0295), .946: (.948, -.030),
        .970: (.9745, -.0305),
    }
    return heads.get(round(x, 4), (x, -.031)) if side > 0 else (x, -.031)


def tail_hinges(assembly):
    """Fit the moving surfaces to the clevises and fixed hinge pins."""
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    from skin_foils import CLEVISES, ELEV

    moving = assembly.group("ControlSurfaces/Elevator", "elevator")
    skin = Cast(assembly.meshes["ControlSurfaces/Elevator/Surface"], 2)
    from skin_foils import TRIM_EDGES, ELEV_BEADS, bead_stations, trim_line, elev_te_y, rib_start
    pressed = Fasteners(moving("Rivet", "Pressings"))
    flap = Cast(assembly.meshes["ControlSurfaces/Elevator/TrimTab/Surface"], 2)
    tab = assembly.group("ControlSurfaces/Elevator/TrimTab", "elevator",
                         assembly.metadata["ControlSurfaces/Elevator/TrimTab/Surface"][2])
    tab_heads = Fasteners(tab("Rivet", "Pressings"))
    for s in (-1, 1):
        root_sheet(moving, skin, pressed, s)
        lower_cross_pin(moving, s)
        # Each pressing has a pair of button runs, one on each flat shoulder.
        # The original die determines which shoulders clear a pocket.
        # Keep the surveyed gap pattern independent of the bead correction.
        runs = zip(ELEV_BEADS, bead_stations(s))
        for ref, x in ((a + d, b + d) for a, b in runs for d in (-.012, .012)):
            if min(abs(ref - c) for c in CLEVISES) > .063:
                for face in (-1, 1):
                    pressed.head(*skin.seat(nose_pressing(s * (x - rib_start(x)), face), face))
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
            hw("Oxide", "SparWell").box(p + .037 * Y, (.041, .004, .055), .002, 3)
            for sign in (-1, 1):
                if station > 1:
                    continue
                pitch = {
                    CLEVISES[0]: (0.0254, 0.0508),
                    CLEVISES[1]: (0.0165, 0.0395),
                }[station]
                for nominal in pitch:
                    for face in (-1, 1):
                        offset = nominal
                        setback = 0.0267 if station < 0.6 else 0.030 + 0.001 * (offset > 0.03)
                        if s > 0 and face > 0:
                            # The two inner pitches share a die. The middle pair is staggered.
                            if station < .6:
                                offset = .02695 if offset < .03 else .0539
                                setback = .02825
                            else:
                                setback = .0262 if offset < .03 else .0298
                                offset = (.0161 if sign < 0 else .0177) if offset < .03 else .0394
                        pt, n = skin.seat((x + sign * offset, -setback), face)
                        stud(moving("Fasteners", "HingeScrews"), pt, n, 0.004)
        # Outside pocket has a flush row and a single large screw on the fixed lip.
        outer = ((1.458, .028), (1.4912, .0233), (1.5254, .024), (1.550, .0221))
        if s > 0:
            outer = [(x, .0262) for x in (1.4633, 1.4903, 1.5173, 1.5363)]
        for x, setback in outer:
            host = skin if x < 1.544 else Cast(assembly.meshes["ControlSurfaces/Elevator/BalanceHorn"], 2)
            pressed.head(*host.seat((s * x, -setback), 1))
        stud(hw("Fasteners", "HornBolts"), np.array([1.4664 * s, -4.8179, -.1853]), Z, 0.0051)
        elevator_root(assembly, hw, moving, s)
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
        part("Chrome").box(p + 0.014 * n + z * Z, (0.015, 0.046, 0.002), .00070, 3)
    for sign in (-1, 1):
        emitter_board(assembly, part, p, n, hand, nav, sign)
        q = p + 0.019 * n + sign * 0.014 * Y + 0.002 * Z
        stud(part("Fasteners"), q, n, 0.0032)
    lens = assembly.group("Airframe/WingLights", "cabin_glass")("CoverGlass", "TipLens" + hand)
    lens.loft([p + 0.004 * Y + h * n + k * rim for h, k in (
        (0.0058, 0.881), (0.014, 0.871), (0.022, 0.852), (0.026, 0.809),
        (0.029, 0.752), (0.031, 0.651), (0.032, 0.519), (0.0325, 0.311))])


def tip_joint(part, wing, side):
    """Trace the return seam around the navigation lamp shoe in 0456."""
    from skin_rivets import lap

    skin = Cast(wing)
    edge = part("LapEdge", "EndCapJoint")
    # The cap line turns from the shoulder onto the underside.
    line = wd.lights.shoe_yz
    for start, end in zip(line, line[1:]):
        lap(edge, skin, side, start, end, .38, step=.006)
    for yz in wd.lights.shoe_mount_yz:
        stud(part("Fasteners", "EndCapScrews"), *skin.seat(yz, side), .0038)


def lamps(assembly):
    wing = assembly.meshes["Airframe/HighWingTrim"]
    part = assembly.group("Airframe/WingLights", "wing_hardware")
    for s, hand, nav in ((-1, "Left", "NavRed"), (1, "Right", "NavGreen")):
        p = np.array(wd.lights.nav_xyz) * [s, 1, 1]
        n = s * X
        tip_lens(assembly, part, p, n, hand, nav)
        tip_joint(part, wing, s)
        button = p + .028 * n - .0225 * Z + .004 * Y
        part("Chrome", "LensClip").box(button, (.009, .014, .009), .003, 3)
        stud(part("Fasteners", "LensScrews"), button + .003 * n, n, .0027)
    # Replace exactly the leading strips over the lamp bay with a transparent sheet.
    a = np.vstack(wing.points)
    f = np.vstack(wing.faces)
    q = a[f]
    x = q[:, :, 0].mean(1)
    inner, outer = wd.lights.landing_x
    selected = (x < -inner) & (x > -outer) & (q[:, :, 1].mean(1) > wd.lights.cut_y)
    used, remap = np.unique(f[selected], return_inverse=True)
    cover = assembly.group("Airframe/WingLights", "cabin_glass")("CoverGlass", "LandingLightCover")
    cover.add(a[used], remap, np.vstack(wing.normals)[used])
    wing.faces = [f[~selected]]
    part("AnodizedBlack").box(wd.lights.housing_xyz, (0.35, 0.026, 0.116), 0.014, 2)
    for xyz, name in zip(wd.lights.landing_centers, ("LandingLight", "TaxiLight")):
        p = np.array(xyz)
        part("Chrome").revolve(p, Y, [(0, 0.029), (0.021, 0.043), (0.024, 0.043)], 16)
        assembly.group("Airframe", "landing_light")("LandingLens", name).revolve(
            p, Y, [(0.022, 0.039), (0.026, 0.039), (0.032, 0.031), (0.034, 0.005)], 20
        )


def build(assembly):
    assembly.write()
    aerials(assembly)
    boarding(assembly)
    # Keep the flange hardware on the probe seat measured in 0432–0434.
    airframe_hardware.pitot_probe(assembly, assembly.stage, survey.jig([*wd.survey.pitot_xy,0])[:2], surveyed=True)
    airframe_hardware.fuel_vent_tube(assembly, assembly.stage)
    airframe_hardware.stall_warning(assembly, assembly.stage, 91.25 * INCH, z=survey.jig(survey.surface(91.25*INCH,0))[2]-.012)
    ports(assembly, Cast(assembly.meshes["Airframe/HighWingTrim"], 2))
    lamps(assembly)
    tail_hinges(assembly)
    for side in (-1, 1):
        undercarriage.brakes(assembly, side)
        undercarriage.weathered_main(assembly, side)


def install_receiver(assembly):
    """Seat the warning, receiver and skirt together on the finished cone."""
    part = assembly.group("Airframe", "cabin_exterior")
    hardware = assembly.group("Airframe/AntennaHardware", "cabin_exterior")
    dorsal_receiver(part, hardware, Cast(assembly.meshes["Airframe/TailCone"], 2))

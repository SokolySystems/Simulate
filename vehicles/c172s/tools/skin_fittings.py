"""Re-seat the outside equipment on the new plating. No poses copied from a render."""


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
from skin_mesh import fair_rim, Cast, Fasteners, grid, joint, patch, pierce, stud
from skin_foils import wing_control

from skin_receiver import dorsal_receiver
from stations import FIREWALL_Y, INCH, main_axle, STRUT_X, TIE_X, TIE_Y


FIXTURES = wd.fixtures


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
    p = np.array([0, -5.3675, 1.4461])
    hw("HardRubber").revolve(p, Z, [(-0.05, 0.032), (-0.038, 0.032), (-0.036, 0.028)], 32, seated=True)
    part("WhitePaint", "BeaconFoot").revolve(
        p, Z, [(-.057, .019), (-.044, .030), (-.036, .032)], 32, seated=True
    )
    # Smoked upper ferrule and thin lower retaining band around the
    # clear lens. The light channel owns only the lens between them.
    hw("HardRubber", "BeaconFerrule").revolve(
        p, Z, [(-.015, .032), (-.010, .0345), (-.005, .034), (-.001, .030)], 92, seated=True
    )
    hw("BrakeSteel", "BeaconRing").revolve(
        p, Z, [(-.039, .034), (-.035, .0347), (-.033, .033)], 92, seated=True
    )
    hw("Chrome", "BeaconSocket").revolve(
        p, Z, [(-.036,.025),(-.031,.026),(-.029,.014)],20)
    assembly.group("Airframe", "beacon_light")("LensClear", "BeaconCore").revolve(
        p, Z, [(-.030,.012),(-.026,.020),(-.016,.020),(-.012,.009)],20)
    assembly.group("Airframe", "cabin_glass")("CoverGlass", "BeaconLight").revolve(
        p, Z, [(-0.04, 0.030), (-0.032, 0.034), (-0.013, 0.034), (-0.005, 0.031), (0, 0.017)], 92, seated=True
    )


def supports(assembly, side, hand, wing):
    """Teardrop strut, flared cuffs and a stepped spring cover in the axle frame."""
    # The lower flange stays seated on the belly. Centre the neck on the
    # strut line from 0435 and 0458, extending through the upper socket.
    root = np.array([0.522 * side, 0.537, -0.453])
    tip = wing.point((2.5349 * side, .218), -1)
    direction = unit(tip - root)
    assembly.group("Airframe", "wing_strut")("WhitePaint", "LiftStrut" + hand)
    c, s = circle(20)
    section = np.stack((.0570 * c, .0205 * s * (1 + 0.34 * c)), 1)
    upper_cuff(assembly, wing, tip, direction, section)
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
    # The rear flat of the spring fairing continues straight below the
    # boot. Keep the hidden end under the socket rather than flaring it.
    for t, w, h in [
        (-0.029, 0.226, 0.127),
        (0, 0.22, 0.115),
        (0.035, 0.175, 0.082),
        (0.09, 0.163, 0.072),
        (0.14, 0.159, 0.070),
        (0.16, 0.157, 0.069),
        (0.31, 0.147, 0.065),
        (0.5, 0.134, 0.062),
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
        # 0435 and 0437 give the broad face and the straight cuff line.
        # Fade into the measured outboard joint before the hose clamp.
        flat = np.interp(t,[.06,.16,.69,.90],[0,1,1,0])
        across = s*(1+.22*c)
        across = across + flat*(np.clip(1.15*across,-.98,.98)-across)
        rings.append(
            (end - center - np.interp(t, [.50, .69, .82], [0, .55, 1]) * (outer - center)) * (t - 1)
            + lap_shift * np.interp(t, [.65, .80, .901, 1], [0, 1, 1, 0])
            + np.outer(0.5 * w * c - aft, Y)
            + np.outer(side * 0.5 * h * across, Z)
            + np.interp(t,[0,.17,.45,.68,.86],[0,.002,.004,.005,0])*Z
        )
    spring.loft(rings)
    undercarriage.brake_line(assembly, side, hand, center, end)

    travel = end - center
    axle_cuff(assembly, side, hand, end, end - outer, spring, lap_shift)
    if side == -1:
        # Small cast step on the port leg only. Move it with the spring.
        pad = center + .511 * travel + np.array(FIXTURES["boarding_mm"])*.001 - end
        # 0435, 0437 and 0449 locate the tread independently of the axle.
        # The shortened boss still beds on the upper face of the loaded leg.
        pad += np.array([-.0065,-.01999,-.04171])
        name = "BoardingTread"
        tread = assembly.group("Airframe", "spring_left")("Enamel", name)
        assembly.origins["Airframe/" + name] = end
        tread.box(pad, (.058, .011, .084), .012, 3, (X, Z, -Y), .001)
        tread.revolve(pad,Z,[(-.050,.015),(-.041,.016),(-.029,.013),
                             (-.021,.013),(-.011,.018),(-.005,.025)],16)
        for x in (-.016, 0, .016):
            for y in np.linspace(-.029, .029, 5):
                stud(tread, pad + x * X + y * Y + .005 * Z, Z, .003)


def fresh_air_scoop(base, group, side):
    """Recessed D mouth with a short returned lip, outboard of each root cap."""
    # Work on the forward tangent. Take the skin height from the same
    # span station so the thin lip meets the rolled edge on either side.
    wing = Cast(base, 1)
    sx = side * wd.root.scoop_x
    scoop_z = survey.fixed(abs(sx),"Flap")[16,2]-.0095
    arc = np.linspace(0, np.pi, 15)
    shape = np.array([(.021, .005), (.020, .009), (.017, .010),
                      (-.017, .010), (-.020, .009), (-.021, .005),
                      *zip(-.021*np.cos(arc), -.016*np.sin(arc))])

    def rim(scale, height):
        return np.array([wing.point((scoop_z + z*scale, sx + x*scale), 1) + height*Y
                         for x, z in shape])[::-1]

    lip = rim(1.14, 0)
    pierce(base, (scoop_z, sx), np.array([.020, .026]), 1, 1, lip,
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
    eye = np.array([np.copysign(TIE_X, tip[0]), TIE_Y, tip[2]-wd.spars.tie_drop])
    part("Forging").bar(eye + .021 * Z, eye + .074 * Z, .014, 12, .021)
    part("Brushed").revolve(
        eye, Y, [(-.008, .018), (-.008, .024), (-.005, .027), (.005, .027),
                 (.008, .024), (.008, .018), (.005, .016), (-.005, .016)], 20, True
    )
    for q in uv[[1, 4, 7, 9, 11, 14, 17, 19]]:
        p, n = wing.seat(.07 * tip[:2] + .93 * q, -1)
        stud(part("Fasteners", "CuffScrews"), p + .003 * n, n, .0034)


def socket(assembly, wall, side, mount, lip, throat, direction, gear=False):
    """Seat the flange on the unpunched body. Roll a fillet into the tube tangent."""
    hardware = assembly.group("Airframe/ExteriorHardware", "gear_struts")
    # The spring flange turns under the chine. Sample that one in a
    # diagonal chart so that the bottom return stays a single-valued graph.
    chart = np.eye(3)
    if gear:
        from surfaces import Mesh
        chart = np.stack((unit(X-side*Z),Y,unit(Z+side*X)))
        shell = Mesh()
        points = wall.tri.reshape(-1,3) @ chart.T
        shell.add(points,np.arange(len(points)).reshape(-1,3),wall.normals.reshape(-1,3) @ chart.T)
        wall = Cast(shell)
    def land(t, h):
        u = lip.mean(0) + t * (lip-lip.mean(0))
        return np.array([wall.point(q, side, h) for q in u]) @ chart
    foot = land(1., .0019)
    heel = land(.86, .0024)
    # Centre the two ends of a cubic fillet on corresponding section points.
    guide = throat - (.027 if gear else .023)*direction
    rings = [land(1., -.008),foot,land(.962,.0026)]
    for t in (0.,.22,.43,.63,.81,1.):
        v = 1-t
        rings.append(v**3*heel + 3*t*v*v*land(.65,.0034) +
                     3*t*t*v*guide + t**3*throat)
    if gear:
        # Tight return and shadow under the straight cut, normal to
        # the strut. Retain the full relief through the spring stroke.
        axis = np.array([side,.0,-.53])
        offset = np.outer((throat-throat.mean(0))@unit(axis),unit(axis))
        rim = throat-.75*offset
        rings[-2] = .5*(rings[-3]+rim)
        rings[-1] = rim
        throat = rim
        hardware("DoorSeal","SpringSeam").sweep(
            rim+.001*direction,.00068,direction,8,closed=True)
    rings.append(throat+.002*direction)
    mount.loft(rings)
    for index in (2,8,12,18):
        p = land(.908,.0024)[index]
        _, normal = wall.seat((chart @ p)[1:],side)
        normal = normal @ chart
        stud(hardware("Fasteners","CuffScrews"),p,normal,.00355)


def strut_shoe(assembly, wall, side, strut, root, direction, section):
    """Flared lift-strut socket and the removable spring boot on the lower longeron."""
    c, s = circle(len(section))
    along = unit(Y - direction * direction[1])
    across = unit(np.cross(direction, along))
    rim = np.outer(section[:, 0], along) + np.outer(section[:, 1], across)
    # The upper rear quadrant passes under the radius of the open door.
    y = .452 + .118*c
    z = -.430 + side*.074*s*(1+.15*c)
    z = np.minimum(z,np.interp(y,[.33,.355,.38,.41,.45],[-.418,-.402,-.382,-.36,-.35]))
    socket(assembly,wall,side,strut,np.c_[y,z],root+.079*direction+1.053*rim,direction)
    gear = assembly.group("Airframe/ExteriorHardware","gear_struts")("Enamel")
    # The boot wraps the sprung leg at its neutral exit, clear of the tread post.
    y = -.462 + .131*c
    z = .010 + side*.085*s + .012*c
    neck = np.array([side*.592,-.470,-.560])
    tube = neck + np.outer(.083*c,Y) + np.outer(side*.039*s*(1+.22*c),Z)
    socket(assembly,wall,side,gear,np.c_[y,z],tube,unit(side*X+.12*Y-.53*Z),True)


def lift_struts(assembly):
    """Join the socket centres on the finished wing and carry each sleeve along that line."""
    wing = Cast(assembly.meshes["Airframe/HighWingTrim"], 2)
    c, s = circle(20)
    section = np.stack((.0570 * c, .0205 * s * (1 + .34 * c)), 1)
    # The tube continues inside the socket so its thin trailing lip also seats.
    from skin_features import cheek
    wall = cheek(assembly.meshes)
    t = np.linspace(.028, 1.007, 17)
    for side, hand in ((-1, "Left"), (1, "Right")):
        root = np.array([side * .536, .434, -.434])
        tip = wing.point((side * 2.535, .231), -1)
        strut = assembly.meshes["Airframe/LiftStrut" + hand]
        strut.sweep(root + np.outer(t, tip - root), .98 + .04 * t, Y, section=section)
        strut_shoe(assembly, wall, side, strut, root, unit(tip-root), section)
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
            xy = lap_shift[:2] + [.1361, -.0118] + np.outer((u + left) / 38, [.0005, -.0226])
            xy += np.outer(v, [.00054, -.00001])
            rings.append(np.array([leg.point(p, 1, .00068) for p in xy]))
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
    # 0458 shows a T-shaped pan and a broad, straight lever. On
    # the port door the thin curved pull turns down past its pan.
    if side > 0:
        part("DoorSeal").box(q-.0008*n,(.036,.003,.067),.004,3,axes)
    part("Brushed").box(q+.005*n,(.016,.017,.050),.004,4,axes,.001)
    lever = [q + a * n + b * Z for a, b in (
        (0.010, 0.013), (0.016, 0.011), (0.023, 0.001), (0.028, -0.029), (0.026, -0.045)
    )]
    if side > 0:
        part("TurnedAluminium","LatchPull").box(q+.015*n,(.019,.008,.067),.003,4,axes,.0014)
    else:
        part("Chrome").sweep(catmull_rom(lever, 4), 1, Y, section=rounded(.010,.006,.002,4))
    for y in (-.009,.009):
        stud(part("Fasteners"), q+.007*Z+y*Y, np.sign(y)*Y, .00265)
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
    # A rolled white lip surrounds the grit. On the right the binder shows
    # through the abraded grit. Both finishes use millimetre-scale grain.
    grip = "GripBlack" if side < 0 else "GripPrimer"
    hw(grip,"StepTread" if side < 0 else "StepWorn").box(mid+.0016*up,(width-.005,.00095,length-.006),
                              .006,4,axes)
    centre = mid + (width*.5-.0017)*across-.0014*up
    metal.bar(centre-(length*.5-.006)*fore,centre+(length*.5-.006)*fore,.0021,10)
    # Short scuffs across the outer roll in 0435/36, heavier towards
    # the aft half. The grain in the tread remains a material property.
    wear = hw("TurnedAluminium","TreadLip")
    nicks = [(-50,2.7),(-38,1.3),(-32,3.1),(-18,1.1),(-8,2.2),(1,1.),(19,2.8),(45,1.6)]
    for y,w in (nicks if side < 0 else nicks[1::2]):
        along = centre+.001*y*fore
        grid(wear,[[along+sign*.0005*w*scale*fore+
                    .00216*(np.cos(a)*across+np.sin(a)*up)
                    for a,scale in [(-.45,.18),(.11,.84),(.58,1.),(1.18,.11)]]
                   for sign in (-1,1)],side>0)
    # 0435 has a few narrow toe rubs at the aft edge of the grit.
    if side < 0:
        for x,y,span in ((-.008,-.059,.028),(-.005,-.063,.016),(.001,-.061,.021)):
            start = mid+.00218*up+x*across+y*fore
            line = [[start+a*span*fore+(.003*a+w*sign)*across
                     for a,w in ((0,.00008),(.22,.00049),(.68,.00027),(1,.00004))]
                    for sign in (-1,1)]
            grid(hw("DryRubber","ToeScuff"),line,False)


def boarding(assembly):
    hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    p = Cast(assembly.meshes["Airframe/TailCone"], 2).point((0, -4.45), -1)
    # Forged tail eye. Bolts and washer stay above the surveyed low point.
    hw("Forging", "EyeFoot").box(p-.002*Z, (.039,.006,.062), .008, 2, axes=(X,-Z,Y))
    for dy in (-.021, .021):
        q = p + dy*Y - .005*Z
        hw("OldZinc", "EyeBolts").bar(q,q-.001*Z,.005,10)
        hw("DullAlloy", "EyeBoltsHex").bar(q-.001*Z,q-.004*Z,.0038,6)
    hw("OldZinc", "EyeShoulder").revolve(p, -Z, [
        (.004,.016),(.007,.016),(.009,.014),(.014,.0135)],18)
    tie(hw, p, X)


def tie(hw, p, normal):
    hw("Forging").bar(p + 0.005 * Z, p - 0.021 * Z, 0.014, 10)
    a, b = circle(16)
    ring = p - 0.04 * Z + 0.024 * (np.outer(a, np.cross(Z, normal)) + np.outer(b, Z))
    hw("Brushed").sweep(ring, 0.005, normal, 7, True)


def sump(hw, wing, heads, s):
    """Lower spar splice, unequal button pitches and the drain surround in 0431."""
    from skin_rivets import lap

    # Millimetres along the lower skin. The two short doublets have
    # noticeably wider heads than the adjacent middle row.
    drain = layout.jig_xy(next(r for r in layout.records(s, -1, ("drain",)) if r.id == "D3"), s)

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
        lap(panel, wing, -1, fixture_xy("lap_start"), fixture_xy("lap_end"), .24, step=.028)
        # 0431. One shoe across the spar lap, two staggered attachments aft.
        for xy in ((-.65285,-.56323),(-.68048,-.56289),(-.67543,-.60049),(-.67348,-.63378)):
            uv = survey.jig([*xy,0])[:2]
            stud(hw("BrakeSteel","RootScrews"), *wing.seat(uv,-1), .00265)
        rib = [wing.point(survey.jig([-.6629,y,0])[:2],-1,.0009) for y in np.linspace(-.5047,-.572,7)]
        hw("Enamel","RootFold").sweep(rib,.0016,X,8)
    else:
        lap(panel, wing, -1, (.7833, -.5194), (.9553, -.5194), .48)
    p, n = wing.seat(drain, -1)
    drain_valve(hw, p, n, "D3")
    # 0431. The four heads sit on a 27 mm circle around the valve.
    # Two hits in the earlier survey fell beneath the spanner flats.
    for x, y, radius in ((-11.05,8.32,2.05),(8.48,10.01,2.55),
                         (10.17,-9.55,2.47),(-9.09,-10.53,2.1)):
        heads.head(*wing.seat(drain+.001*np.array([s*x,y]),-1),radius*.001)
    # On the port side only, a broken crescent of sealer just outboard
    # of D3 and fine discolouration that dies away short of the spar.
    if s < 0:
        for material, line in [
            ("Baffle", [(11,10,.14),(13.8,9,.46),(14.6,5,.81),(15.3,3,.67),
                        (17.4,1.8,.51),(17.8,-1,.36),(17.3,-7,.64),(16.3,-8,.12)]),
            ("Patina",[(10.6,8,.35),(12.7,5,1.45),(12,3,.63),(14.1,1,.86),
                       (13.6,-3,1.09),(14,-5,.35),(13,-7,.1)]),
            ("PaintLap",[(17.6,-7,.56),(17.3,-10,.79),(17.4,-12,.2),(16.4,-17,.04)]),
            ("PaintLap",[(9,-11,.15),(8.6,-12,.51),(8.9,-14,.15),(8.5,-16,.04)]),
        ]:
            wake = [[wing.point(drain+.001*np.array([-x+dx*w,y]),-1,.00013)
                     for x,y,w in line] for dx in (-1,1)]
            grid(hw(material,"SumpTrace"+material),wake,True)
    # The cross-head beside the lap in 0431 is 4.56 mm across the rim.
    cross = fixture_xy("cross") if s < 0 else (.87228, -.49750)
    stud(hw("Fasteners"), *wing.seat(cross, -1), .00228, recessed=True)


def drain_valve(hw, p, n, name):
    """S2020-3. Recess the check in a bevelled hex with a thin seat."""
    inboard = name == "D3"
    # The outboard forward seat projects below the skin in 0432–34.
    # Retain the centre of the tank penetration and the valve length.
    rise = .00235 if name == "D2" else 0.
    hw("TurnedAluminium","SumpBase" if inboard else "DrainLip").revolve(p,n,[
        (-.002,.0102),(.0005+rise,.0102),(.001+rise,.0096),(.0011+rise,.008),
        (.0007+rise,.0077),(-.0005,.0077)
    ],32 if inboard else 12,True)
    hw("ValveAlloy","DrainBody" if inboard else "DrainStem").revolve(p,n,[
        (0,.00955),(.0047,.00955),(.0052,.00886),(.0052,.0038),(.0045,.0033),(.002,.0033)
    ],6,True)
    hw("Oxide","DrainBore").bar(p+.001*n,p+.003*n,.00335,16 if inboard else 12)


def root_hatch(hw, skin, side, uv, row):
    """MM 6-20-02 Fig 3, fuel line access HB. 0431 fixes the aft outer corner."""
    def rim(d):
        outline = rounded(row.span_mm*.001-2*d, row.fore_aft_mm*.001-2*d, .037-d, 8)
        # The outboard edge sweeps in towards the aft screw on the port lid.
        if side < 0:
            outline[:,0] += .0036*np.clip((-outline[:,0]-.027)/.025,0,1)
        return np.array([skin.point(uv+q, -1) for q in outline])
    # 0431 fixes the aft run. In 0399 the port rim above the inner head is plain.
    for x, y in [(783,-433.5), (765.5,-475.5), (724.5,-484), (674,-484),
                 (653,-425), (661,-357), (719,-343), (770,-351), (782,-389)]:
        if side < 0 and x == 661:
            continue
        seat = survey.jig([side*x*.001, y*.001, 0])[:2]
        stud(hw("Baffle", "HatchScrews"), *skin.seat(seat, -1), .00375, recessed=True)
    return [rim(0.), rim(.0011)]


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
            if row.id == "510/610HB":
                rings = root_hatch(hw, skin, s, uv, row)
            else:
                rings = [np.array([skin.point(uv+r*q,-1) for q in np.stack((a,b),1)])
                         for r in (radius,radius-.002)]

            pierce(base,uv,radius+.004,2,-1,rings[0],
                   window=lambda t: t[:,:,2].mean(1)<rings[0][:,2].mean()+.045)
            if row.id=='510/610MB':
                # The inspection lid spans both faces of the lower return.
                # Form the inside flange around the same aperture.
                inner = np.array(rings)+.005*Z
                pierce(base,uv,radius+.004,2,1,inner[0],
                       window=lambda t: t[:,:,2].mean(1)<rings[0][:,2].mean()+.045)
                joint(hw("Seam"), *inner, Z, depth=.001)
                hw("Enamel").cap(inner[1])
            joint(hw("Seam"), *rings, -Z,depth=.002)
            hw("Enamel").cap(rings[1][::-1])
            # HB has its own surveyed screw pattern, unlike the round lids.
            if row.id == "510/610HB":
                continue
            for i in (9,21,33):
                stud(hw("Fasteners"), skin.point(uv+(radius-.013)*np.array([a[i],b[i]]),-1),-Z,.0052)
        for row in layout.records(s,-1,('drain',)):
            if row.id=='D3':
                continue
            p,n = skin.seat(layout.jig_xy(row,s),-1)
            drain_valve(hw,p,n,row.id)
        wing_motion.linkage(hw,s)


def hinge_spar(hw, p, station):
    """Rear web and boxed doubler under the fixed lip, IPC 55-10-00 Fig 1."""
    # The cheek rotates with the elevator. Leave a narrower fixed
    # shelf below its swept lower edge, all dimensions here in metres.
    span, width = ((.045, .0482) if station > 1 else
                   (.0407, .0407) if station > .7 else (.038, .0362))
    # The bright returns visible in 0475 include the back sheet above
    # the moving covers. The hidden floor stays in shadow.
    painted = .7 < station < 1 or (station > 1 and p[0] > 0)
    web = hw("HeelSheet", "PaintedSpar") if painted else hw("ReturnPrimer", "SparWell")
    web.box(p+.039*Y-.0148*Z, (span,.002,.0556))
    skirt = hw("WellShadow", "WellLiner")
    skirt.box(p+.02275*Y-.042*Z, (width,.0335,.002))
    for side in (-1, 1):
        foot = p + .037*Y + .011*side*X - .008*Z
        # 0474/76. The shelf below the eye is a recessed return of
        # the back web. Keep the underside clear between the ears.
        # The middle pair of exposed doublers in 0475 have a light
        # finish. The inner and outer knuckles look into the primer.
        bolt = hw("BrakeCasting","SparBolts")
        if station > 1:
            web.box(foot, (.019, .0021, .023))
            hw("ReturnPrimer", "WebReturn").box(foot-.0105*Z-.0018*Y, (.017,.003,.0016))
            for dz in (-.005, .006):
                t = foot+dz*Z
                bolt.bar(t,t-.002*Y,.00225,8,.0017)
        else:
            # The top view shows a single head on each horizontal
            # return. Seen from aft, the light folded face hides the
            # shank. Stop short of the centre hanger and swept cheeks.
            middle = station > .7
            pad = hw("HeelSheet", "MiddleDoubler") if middle else hw("WellPrimer", "InnerWebReturn")
            ledge = p+.015*Y-.007*Z+.0111*side*X
            pad.box(ledge+.0085*Y, (.016,.017,.0016))
            height = .026 if middle else .012
            pad.box(ledge-.0006*Y+(.0002-.5*height)*Z, (.016,.0016,height))
            pad.box(ledge+.016*Y-.0058*Z, (.016,.0016,.012))
            t = ledge+.0095*Y
            bolt.bar(t,t+.0025*Z,.00225,8,.0017)
    # The arm is one pressed strap with a rounded eye. Leave daylight
    # between the strap and the moving fork, but no path into the wing.
    arm = hw("RecessSteel", "PocketHanger")
    arm.box(p+.018*Y,(.014,.0029,.042),.004,3,axes=(Z,X,Y))
    # Folded edge of the two plies seen in 0474 and 0477.
    edge = hw("OldZinc", "BracketRivets")
    edge.bar(p + .003*Y + .007*Z, p + .036*Y + .007*Z, .00031, 6)
    bearing = hw("PinSteel", "BronzeRace") if station < .7 else hw("DullAlloy", "HingeRace")
    half = .002 if station > 1 else .00265
    bearing.bar(p-half*X,p+half*X,.0068,14)
    for side in (-1,1):
        for y in (.019,.026):
            t = p+y*Y
            hw("DullAlloy","HangerBolts").bar(t,t+side*.0019*X,.0016,7)


def hinge_pin(hw, p, station):
    """Single AN bolt, slotted nut and splayed split pin at the common axis."""
    # 0476 looks at the castellated end inboard. On the port balance
    # the braid is on the inboard end instead. Dimensions in metres.
    direction = -np.sign(p[0]) * X
    root = p + (.00385 if station < 1 else .0047)*direction
    head = 2*p-root
    # Extra packing under the middle head and inner nut. Keep the
    # bolt coaxial with the hinge instead of translating the bearing.
    washer = hw("OldZinc", "PinEnd")
    if .7 < station < 1:
        washer.bar(head,head-.0023*direction,.0031,10)
        head -= .0023*direction
    elif station < .7:
        washer.bar(root,root+.0012*direction,.0031,10)
        root += .0012*direction
    hw("BrakeSteel").bar(head-.002*direction,root+.0031*direction,.00165,10)
    nut = hw("OldZinc","HingeNut")
    nut.bar(head,head-.0025*direction,.0026,6)
    nut.bar(root,root+.00175*direction,.00285,6)
    for a in np.arange(6)*np.pi/3:
        u = np.cos(a)*Y + np.sin(a)*Z
        nut.box(root+.00215*direction+.002*u, (.0011,.001,.0014),
                axes=(direction,u,np.cross(direction,u)))
    t = root+.0026*direction
    nut.sweep([t-.0032*Z-.00085*direction,t-.0016*Z,t+.0029*Z,
               t+.0036*Z+.0006*direction,t+.0029*Z+.0011*direction],.00031,Y,5)


def socket_liner(seal, q, lip, half):
    """Turn the light seal up under the cylindrical nose of the elevator."""
    # In the neutral sheet chart Z is 17 mm below the pin datum.
    # The centre clears the hanger. The outer folds reach farther
    # forward on either side of the doubler to keep the lap at -28°.
    def bend(centre, start, end, profile):
        rows = [centre + .001 * np.array([[u, y, z+17] for u in (start, end)])
                for y, z in profile]
        grid(seal, rows, end < start)

    # The first socket is offset from its pin. Lap the two small
    # folds behind the ears without moving the cheeks of the opening.
    extra = 2.5 if abs(q[0]) < .7 else 0.
    bend(lip, -half-extra, half+extra, [(17,-34),(20,-34),(21,-31),(22,-25),(23,-18)])
    for side in (-1, 1):
        outer = side*(half+2.8)
        bend(lip, outer-(13+extra)*side, outer, [(19,-30),(23,-20),(26,-18),(29,-20)])
        bend(q, 16.9*side, side*(half+6), [(23,-20),(28,-14),(31,-8)])
        cheek = lip + .001*side*(half-1)*X
        grid(seal, [[cheek + .001*(y*Y + z*Z) for y in (16,23)]
                    for z in (-16,-1)], side < 0)


def clevis_seat(hw, moving, p, q, station):
    """IPC 55-20-00 Fig 1 details B and C, photographed in 0474, 0476 and 0477."""
    from skin_foils import socket_rim, socket_setback
    offset, width, height = socket_rim(station)
    lip = q + np.sign(q[0])*offset*X
    setback = socket_setback(station)
    hinge_spar(hw, p, station)
    # One continuous bent channel around the well, radiused at its
    # bottom corners. Fold the sides under the rolled nose. The long
    # overlap faces the inside of the closed stabilizer at full stroke.
    middle = .7 < station < 1
    wall = moving("WellPrimer", "MiddleRibs") if middle else moving("ReturnPrimer", "ClosingRibs")
    seal = moving("WellPrimer", "MiddleLiner") if middle else moving("WellShadow", "SocketFloor")
    span = width + .001
    u = span/2
    for side in (-1,1):
        # The moving skin chart sits 17 mm below the bearing datum.
        path = np.array([[u+.001, .023], [u-.0004,.022], [u-.0004,-.013],
                         [u-.001,-.015], [u-.003,-.0165],[u-.006,-.017]])
        rows = [lip+np.outer(side*path[:,0],X)+np.outer(path[:,1],Z)+y*Y
                for y in (-setback, .003, .015, .024)]
        # Press the side wall inward toward its measured forward
        # tangent. The mouth and the hem have different centres and
        # widths in all three castings. Keep the narrow return attached.
        centre, gap = ((.00145, .0472) if station > 1 else
                       (.0028, .0422) if station > .65 else (-.00345, .04325))
        front = q[0] + np.sign(q[0])*centre + side*gap/2
        delta = front - rows[-1][1, 0]
        for row, fraction in zip(rows, (0, .28, .91, 1)):
            row[:, 0] += fraction*delta
            if station > 1 and np.sign(q[0]) == side:
                row[:, 0] += side*.0018*(1-fraction)
        # Roll below the swept fixed lip, including full down travel.
        rows[3][2:, 1] -= .004
        rows[2][:2, 2] -= .012
        rows[3][:2, 2] -= .021
        grid(wall, rows, side > 0)
        # Tuck a narrow dark return into the cut rather than standing
        # a second thick plate above the inner surface.
        edge = lip+side*(u-.0004)*X
        strip = unit(Y+(.28*delta/(setback+.003))*X)
        seal.box(edge+.15*delta*X-.005*Y+.019*Z,(.0009,.018,.002),
                 axes=(np.cross(strip,Z),strip,Z))
    floor_span = span + (.005 if station < .7 else 0.)
    seal.box(lip+.001*Y-.0175*Z,(floor_span,.038,.0012))
    socket_liner(seal, q, lip, round(width*500))
    # Tuck the liner under the hem and lap the cut face of the lower
    # skin. The balance tube requires an extra 0.85 mm of overlap.
    reach = setback - (.00185 if station > 1 else .001)
    rear = moving("HeelSheet", "MiddleWeb") if middle else moving("WellShadow", "SocketWeb")
    rear.box(lip-reach*Y+.004*Z,(span,.0016,.051))
    # The aft hem is rolled metal, just below the first row of heads.
    edge = moving("Enamel", "SocketHem")
    edge.box(lip-(setback+.0018)*Y+height*Z,(width,.006,.002),.0007,2)
    if station > 1:
        # Rolled end of the pressed tube and the dark recess behind the
        # vertical balance gap. Both belong to the rotating side.
        sign = np.sign(q[0])
        tube = lip - (width/2 + .0005) * sign * X
        moving("ReturnPrimer", "TubeEnd").revolve(tube, sign * X, [
            (-.003, .0317), (.0002, .0317), (.001, .0302), (.001, .027),
            (-.003, .027)], 18, True)
        moving("Oxide", "TipWell").box(q + .035 * sign * X - .008 * Z,
                                        (.006, .045, .022), .002, 3)
        # Starboard has a deeper pale flange facing aft in 0475.
        # The opening on the other side exposes its darker edge in 0474.
        height,coat = (.010,"HeelSheet") if sign>0 else (.005,"ReturnPrimer")
        hw(coat, "TipReturn" if sign<0 else "TipFold").box(
            p + .022*Y + (.0305-height/2)*Z, (.048,.004,height), .001, 3)
    # Fold the two thin ears onto a shallow channel on the elevator
    # spar, leaving the recess open between the ears and the arm.
    bridge = moving("ReturnPrimer", "SocketHeel")
    bridge.box(q-.0126*Y-.0038*Z, (.041,.0015,.009),.002,2,axes=(X,-Z,Y))
    bridge.box(q-.011*Y-.0054*Z, (.041,.0014,.004))
    # 0474 and 0477 show the rounded neck of the two lugs folded back
    # over the heel, with a narrow grease line along each inside edge.
    outer = station > 1
    gauge = .00235 if outer else .00115
    bridge.box(q-.0137*Y+.0004*Z, (.041,.0012,.006),.001,2,axes=(X,-Z,Y))
    for side in (-1,1):
        jaw = q + side*(.00345 if outer else .0033)*X
        leaf = moving("RecessSteel", "Clevis")
        neck = .0238 if outer else .0215
        leaf.box(jaw-(neck/2-.00735)*Y, (.0134,gauge,neck),.0058,4,axes=(Z,X,Y))
        fold = jaw + .0067*Z
        moving("JointOil","KnuckleStain").bar(fold-.008*Y, fold-.003*Y, .00021, 6)
        bridge.box(jaw+.002*side*X-.012*Y+.0008*Z,
                   (.0046,.0014,.012),.00125,2,axes=(X,-Z,Y))
        foot = q + .0129*side*X - .012*Y - .003*Z
        # The rear leaves show through the two inboard mouths in
        # 0451 and 0475. Keep the open central bearing visible from above.
        heel = moving("WellPrimer", "InnerHeel")
        heel.box(foot,(.016,.0014,.021),.0014,2)
        if middle or (outer and q[0] > 0 and side < 0):
            # 0475 resolves both middle flanges, but just the short
            # inboard return under the starboard balance. The longer
            # folds stop before the arc swept against the fixed lip.
            hat = moving("HeelSheet", "HeelReturn")
            top, width = (.032,.0207) if middle else (.029,.0227)
            grid(hat, [[q+side*dx*X+y*Y+z*Z for dx in (.0046,width)]
                       for y,z in ((-.013,.015),(-.012,top-.002),(-.010,top),
                                   (.015,top),(.017,top-.002),(.017,top-.008))], side < 0)
        # Small return at the ends of the pressed mounting flange.
        bridge.box(foot+.007*side*X+.0005*Y, (.0014,.003,.018))
        # The aft fastener is on the horizontal foot, seen end-on
        # above the roll in 0474 and 0476.
        t = foot+.003*side*X+.0096*Z+.0022*Y
        heel.box(t-.003*side*X, (.016,.006,.0013))
        moving("OldZinc","HeelBolts").bar(t,t+.0025*Z,.0021,8,.0016)
        # The lower flange rolls up behind the leaf. A strip of old
        # sealant remains along the fastened edge.
        web = bridge
        web.box(foot-.001*Y-.0125*Z,(.017,.006,.004))
        seam = moving("JointOil","KnuckleStain")
        seam.bar(foot-.0076*side*X+.0007*Y-.009*Z,
                 foot-.0076*side*X+.0007*Y+.009*Z,.00044,6)
        seam.bar(foot-.007*X+.0008*Y-.009*Z,
                 foot+.007*X+.0008*Y-.009*Z,.00062,6)
    hinge_pin(hw,p,station)
    if station > 1:
        ax = -np.sign(q[0])*X
        # The two twisted ends lead back under the black crimp.
        bond = moving("BrakeSteel", "Bond")
        for sign in (-1, 1):
            braid = [q+.0054*ax+.005*Z+sign*.00048*Y]
            for t in np.linspace(0,1,8):
                bend = np.cos(3*np.pi*t)*Y + np.sin(3*np.pi*t)*Z
                braid.append(q+(.006+.008*t)*ax + (.005-.002*t)*Z
                             -.002*t*Y + sign*.00048*bend)
            braid.append(q+(.014+sign*.00048)*ax-.005*Y+.001*Z)
            bond.sweep(braid, .00054, Z, 5)
        moving("HardRubber", "PinEnd").bar(q+.014*ax-.002*Y+.0025*Z,
                                            q+.014*ax-.007*Y, .0017, 8)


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
        t = np.linspace(0, 1, 25)
        t = t*(.36+.64*t)
        stations = tip + np.r_[-tip*t[:0:-1], (distance[-1]-tip)*t]
        path = np.stack([np.interp(stations, distance, q) for q in nose.T], 1)
        # 0469. A broad bedding strip sits against the cone.
        # The white rolled hem on its outboard edge is much narrower.
        weight = _nose_weight(path[:, 1])
        wear = .00018*np.sin(stations*188)+.00011*np.sin(stations*117)
        rubber = .0035 + (.0068+wear)*weight
        # Broad weathered bedding on the cone, with a slim outboard flange.
        gasket = path + (.0012+.0011*weight[:,None])*side*X
        hw("DoorSeal", "RootGasket").sweep(gasket, rubber, X, 9)
        hw("WhitePaint", "RootFlange").sweep(path + (.0052+.0078*weight[:,None])*side*X, .00066, X, 6)
        dorsal_saddle(hw, side, section, fixed, wall, fin)


def _nose_weight(y):
    return np.clip((y+4.18)/.105, 0., 1.)


def dorsal_saddle(hw, side, section, fixed, wall, fin):
    """Fold the two bolted fairings over the cone onto the exposed upper skin."""
    upper = section[section[:, 2] > .322]
    ys, widths = upper[upper[:, 1].argsort(), :2].T[::-1]
    # One straight sheared edge. Following the width of each cross
    # section individually put scallops in the foot of the fairing.
    ends = [-4.716, -4.134]
    land = np.maximum(.098, abs(np.interp(ends, ys, widths)) + .026)
    # Wider toe at the front. The lower drive in 0469 and 0450 is
    # on the return radius, 185 mm from the aircraft centre plane.
    land += [-.006, .027]
    rows = []
    for y in np.linspace(-4.134, -4.716, 30):
        # Carry the lip past the narrowing cone onto the inboard rib.
        x = np.interp(y, ends, land)
        foot = fixed.point((side*x, y), 1)
        edge = []
        # The forward return is lower at the starboard post in 0453.
        height = .500 - .002*np.clip((y+4.48)/.25,0,1)
        if side < 0:
            # In 0473 the exposed top edge stays below the dorsal
            # fasteners. Match its slope all the way to the bearing.
            t = np.clip((-y-4.134)/.582, 0, 1)
            height -= .035*t + .008*t**6
        for z in np.linspace(height, foot[2]+.0013, 24):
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
        roll = np.clip((y+4.46)/.30, 0, 1)
        edge[-3, 0] = max(edge[-3, 0], x-.025-.014*(1-roll))
        edge[-2, 0] = max(edge[-2, 0], x-.013-.008*(1-roll))
        for _ in range(4):
            mid = edge[1:-1, 0]
            mid[:] = np.maximum(mid, (edge[:-2, 0]+2*mid+edge[2:, 0])*.25)
        edge = np.vstack((edge, [x+.007, y, foot[2]+.0008]))
        rows.append(edge*[side, 1, 1])
    # The bolted top edge continues past the stabilizer to the lower
    # clevis. 0450 shows its rolled corner. Carry the last run on a
    # common tangent even where the cone turns in under the bracket.
    for u in (.50, .83, 1.):
        edge = rows[29].copy()
        edge[:, 1] -= .040*u
        # The heel turns away from the moving shoe, leaving the
        # articulation below it free at both stops.
        edge[-6:, 1] += u*np.linspace(0, .016, 6)**2/.016
        edge[:, 2] += .003*u*np.linspace(0, 1, len(edge))
        edge[-5:, 0] -= side*.012*u
        rows.append(edge)
    q = np.array(rows)
    for edge in q[20:]:
        z = edge[:, 2]
        edge[:, 0] = side*np.maximum(side*edge[:, 0], .063+.013*np.clip((.452-z)/.075,0,1)**2)
    for _ in range(9):
        a = q[19:-1, :, 0]
        a[:] = side*np.maximum(side*a, side*(q[18:-2, :, 0]+q[20:, :, 0])*.5)
        a = q[19:, 1:-1, 0]
        a[:] = side*np.maximum(side*a, side*(q[19:, :-2, 0]+q[19:, 2:, 0])*.5)
    if side < 0:
        # 0469 sees the rounded nose of this lap nearly end-on.
        # 0473 constrains the setback between the two corner screws.
        from skin_shoulder import ease
        z = q[0, :, 2]
        q[0, :, 1] -= .0065 * ease((.491 - z) / .045) * ease((z - .369) / .038)
    grid(hw("Enamel", "FinShoe"), q[:18], side > 0)
    grid(hw("Enamel", "Saddle"), q[17:], side > 0)
    hw("Seam", "ShoeSeam").sweep(q[:, 0], .0011, X, 6)
    hw("DoorSeal", "SaddleSeat").sweep(q[:, -1]-.00055*Z, .00072, Z, 5)
    hw("LapEdge", "ShoeSeamEdge").sweep(q[0], .0012, Y, 6)
    hw("Enamel", "ShoeFold").sweep(q[0]-.002*Y, .0015, Y, 6)
    # No centre screw through the cut on the port fairing in 0473.
    for p in q[0, [2, 22]]:
        stud(hw("Fasteners", "ShoeBolts"), p, side*X, .005)
    for p in q[2:30:6, 1]:
        stud(hw("Fasteners", "SaddleScrews"), p, side*X, .004)
    for p in q[4:30:6, -2]:
        stud(hw("Fasteners", "SaddleScrews"), p, Z, .0037)
    stud(hw("Oxide", "SaddleScrewsDark"), q[-1, -3], side*X, .0054)


def root_sheet(moving, skin, pressed, side):
    """Short inboard bead, clipped doubler and two lines of fasteners in 0450–51."""
    from skin_foils import inner_edge

    # Two pressings end against the diagonal cut. Each crown dies into
    # the flat before its shoulder would pass through the edge of the skin.
    for face in (-1, 1):
        # The port upper crests in 0450 stay parallel almost to the
        # diagonal. In 0448 and 0449 the outer one reaches the cut.
        port_top = side < 0 and face > 0
        dies = ((.105, .1115, .111), (.181, .1823, .298)) if port_top else (
            (.111, .116, .104), (.190, .197, .280))
        for start, end, length in dies:
            sections = []
            toe = .002 if port_top else .020
            taper = .010 if port_top else .023
            for aft, h in ((toe, 0), (toe+.010, .0033), (length-taper, .0033),
                           (length-.43*taper, .0021), (length, 0)):
                x = start + (end - start) * aft / length
                land = .0065 if port_top else .008
                sections.append([
                    skin.point((side * (x + dx), -aft), face, h * k - .00008)
                    for dx, k in ((-land, 0), (-.002, 1), (.002, 1), (land, 0))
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
    # The lap approaches the first starboard cheek 5.8 mm farther
    # forward in 0476. Follow the actual pressing to the pocket bank.
    from skin_shoulder import ease
    stations = np.linspace(.079, .489, 174)
    if side > 0:
        advance = .0058 * ease((stations - .225) / .183)
    else:
        # On the port sheet the line meets the toes of the short
        # pressings ahead of the upper rivet row (0448–0450).
        advance = .020 * (1 - ease((stations - .17) / .34))
    grid(lap, [[skin.point((side * x, y + dy), 1, .00031)
                for x, dy in zip(stations, advance, strict=True)]
               for y in (-.020, -.0192)], side < 0)
    # Follow the sheet from cheek to cheek. On the port half the
    # outer run belongs to CapSeam (0474), continuing from the tip.
    spans = [(.535, .804)]
    if side > 0:
        spans.append((.8495, 1.484))
    at = -.0142 if side > 0 else -.017
    for a, b in spans:
        grid(lap, [[skin.point((side*x, y), 1, .00034)
                    for x in np.linspace(a, b, round((b-a)/.002))]
                   for y in (at, at+.0008)], side < 0)


def lower_cross_pin(moving, side):
    """The lower white sleeve in 0450 spans the fork below the main bearing."""
    # Keep the pin on the moving fork. Its upper tangent is visible in 0450.
    axis = side * X
    arm = -.049 * Y - .020 * Z
    pin = arm + .056 * axis
    # Pressed web between the collar and cross pin. The pin remains
    # exposed but the two cheeks no longer read as separate rods.
    web = moving("ReturnPrimer", "ForkWeb")
    v = unit(arm)
    web.box(.078*axis+.49*arm+.010*Z, (.039,.052,.0032), axes=(X,v,np.cross(X,v)))
    lug = moving("ReturnPrimer", "RootLug")
    lug.bar(.064 * axis, pin + .008 * axis, .010, 10)
    lug.bar(.093 * axis, pin + .049 * axis, .010, 10)
    moving("BayPaint", "RootSleeve").bar(pin, arm + .111 * axis, .017, 22)
    moving("BayPaint", "RootCollar").bar(pin, pin + .008 * axis, .019, 20)


def elevator_root(assembly, hw, moving, s):
    """End the moving tube at the fixed bearing ahead of the swept rudder nose."""
    from skin_foils import ELEV

    p = ELEV + .052 * s * X
    hw("Enamel", "RootSeat").bar(
        ELEV + .035 * s * X, p, .020, 22
    )
    hw("Oxide", "RootBush").bar(p, p + s * .005 * X, .021, 22)
    hw("BayPaint", "RootSleeve").bar(p + s * .005 * X, p + s * .013 * X, .019, 22)
    # Beyond the inner collar the sleeve fits inside the rolled
    # nose. The upper tangent is only 15 mm above the hinge axis.
    tube = moving("Enamel", "TorqueTube")
    tube.bar(s * .053 * X, s * .071 * X, .0175, 16)
    tube.bar(s * .071 * X, s * .135 * X, .0128, 16)
    # The yoke below the white sleeve sits in a shadowed recess
    # between the cheeks of the cone.
    shield = ELEV + .062 * s * X - .056 * Z
    # Form the recessed bearing shield around the pivot and terminate
    # the return inboard of the exterior side sheet at the rudder foot.
    hw("Oxide", "BearingShield").box(shield+.010*Z, (.032, .006, .045),
                                    .008, 3, axes=(Y,-X,Z), bevel=.001)
    for end, radius in ((.064, .020), (.092, .0139)):
        moving("BayPaint", "RootRing").bar(s * end * X, s * (end + .009) * X, radius, 16)
    # The exposed fork is on the fixed side, below the root bearing.
    end = ELEV + .065 * s * X - .066 * Z - .002 * Y
    hw("Enamel", "RootLink").bar(end + .091 * Y - .025 * Z, end, .007, 18)
    # The visible short collar in 0450 is painted. Set the pin into
    # a recessed fork instead of leaving it hanging in the slot.
    hw("BayPaint", "RootSleeve").bar(end - .007 * X, end + .007 * X, .012, 18)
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
    # One extra stamping inboard of the cut and a final, short run
    # on the balance. Append their pairs to preserve the pocket IDs.
    horn = Cast(assembly.meshes["ControlSurfaces/Elevator/BalanceHorn"], 2)
    for side, x in ((1, .346), (-1, .328)):
        for dx in (-.012, .012):
            for face in (-1, 1):
                pressed.head(*skin.seat((side*(x+dx-rib_start(x)), -.024), face))
                pressed.head(*skin.seat((side*(x+dx), elev_te_y(x+dx)+.009), face))
                pressed.head(*horn.seat((side*(1.564+dx), elev_te_y(1.564+dx)+.009), face))
        if side > 0:
            for x in (.168, .189, .212, .227):
                pressed.head(*skin.seat((x, -.021), 1))


def emitter_board(assembly, part, p, n, hand, nav, sign):
    """Ceramic LED carriers canted independently on the fore and aft faces."""
    rake = np.deg2rad(54.6 if sign > 0 else 60.0)
    normal = np.cos(rake) * n + sign * np.sin(rake) * Y
    tangent = np.cross(normal, Z)
    axes = tangent, normal, Z
    center = p + (.0035 * n + .0226 * Y + .0013 * Z if sign > 0
                  else .0083 * n - .0196 * Y - .0025 * Z)
    part("AnodizedBlack").box(center - 0.003 * normal, (0.017, 0.003, 0.018),
                              0.0016, 2, axes, 0.0006)
    part("WhitePaint").box(center - 0.0011 * normal, (0.015, 0.001, 0.0155), 0.0004, 2, axes)
    if sign > 0:
        lamp = assembly.group("Airframe", "cabin_exterior")(nav, "NavLight" + hand)
    else:
        lamp = assembly.group("Airframe", "beacon_light")("LensClear", "Strobe" + hand)
    for i in (-1, 0, 1):
        for j in (-1, 0, 1):
            q = center + (.00494 if sign > 0 else .00402) * i * tangent + 0.00442 * j * Z
            if sign < 0:
                # Yellow ceramic under the clear pulsed emitter, no emission of its own.
                at = q + .00042*normal
                tile = [[at + dx*tangent + dz*Z for dx in (-.0018,.0018)]
                        for dz in (-.00188,.00188)]
                grid(part("Phosphor"), tile, True)
            lamp.revolve(q, normal, [(-0.0008, 0.00188), (0, 0.00188),
                                      (0.00053, 0.0016), (0.00075, 0.0010)], 8)


def tip_lens(assembly, part, p, n, hand, nav):
    """N642SP replacement LED unit. Rim ordinates from 0456, depth estimated."""
    # Chord and height relative to the optical centre. The seat has seven
    # degrees of toe. Avoid assuming that the cap screws secure the lens.
    yz = np.array([(-42,-5),(-40,1),(-37,5),(-31,9),(-18,14),(0,20),
                   (11,22.5),(18,23.3),(26,22),(33,18),(39,12),(42,4),
                   (42,-1),(40,-8),(37,-13),(32,-18),(23,-21.5),(14,-23),
                   (4,-23.4),(-7,-23),(-17,-21.5),(-28,-19),(-36,-16),(-40,-12)])
    if n[0] > 0:
        yz = yz[::-1]
    # Keep each measured ordinate. Subdivide the curved rim and the
    # matching turned seat together to avoid a chord showing under glass.
    yz = fair_rim(yz * .001, closed=True) * 1000
    # Angular span on the installed seat, within the depth error of the survey.
    rim = .001 * (np.outer(1.04*yz[:,0], Y - .12*n) + np.outer(.986*yz[:,1], Z))
    # Rolled pad returns into the tip skin. A longer tail carries the aft screw.
    pad = part("WhitePaint")
    skin = Cast(assembly.meshes["Airframe/HighWingTrim"])
    skirt = p + 1.38*rim - .005*Y
    seat = np.array([skin.point(q[1:],n[0]) for q in skirt])
    lip = p - .007*n + 1.19*rim - .003*Y
    pad.loft([seat-.001*n,seat+.00065*n,.64*seat+.36*lip+.001*n,
              .21*seat+.79*lip,lip])

    part("DoorSeal").loft([p - .003*Y + h*n + 1.17*rim for h in (-.0073,-.0055)])
    plate = part("Brushed", "LensPlate")
    plate.loft([p - .003*Y + h*n + 1.15*rim for h in (-.0055,-.004)])
    # Aft countersink in the sloping plate, independent of the two cap screws.
    seat = Cast(plate).point(p[1:] - [.0494, .0057], n[0])
    stud(part("ProbeSteel", "PlateScrews"), seat, unit(n+.12*Y), .0033, recessed=True)
    part("AnodizedBlack").loft([p + h*n + k*rim for h,k in ((-.004,1.01),(-.001,.99))])
    # Rounded driver can between the two ceramic carriers, with a
    # recessed central feedthrough and opposing screws.
    part("BrakeSteel").revolve(p,n,[(-.003,.016),(.003,.016),(.006,.014),
                                  (.007,.011),(.007,.0025),(.004,.0025)],32,True)
    part("Oxide").bar(p+.002*n,p+.006*n,.0025,10)
    for y in (-.008,.008):
        base = p+y*Y-.0125*Z
        part("Brushed","Connectors").bar(base+.001*n,base+.005*n,.0021,6)
    for z in (-.010,.010):
        part("Chrome").box(p + .002*n + z*Z, (.009,.033,.0016), .0006, 2)
    for sign in (-1,1):
        emitter_board(assembly,part,p,n,hand,nav,sign)
        stud(part("ProbeSteel","DriverScrews"),p+.007*n+sign*.008*Y,n,.0027,recessed=True)
    lens = assembly.group("Airframe/WingLights","cabin_glass")("CoverGlass","TipLens"+hand)
    lens.loft([p + h*n + k*rim for h,k in (
        (-.001,1.),(.003,.993),(.009,.946),(.013,.86),
        (.016,.74),(.018,.57),(.01885,.38))])


def lamps(assembly):
    """Install directly in the finished wing coordinate system."""
    part = assembly.group("Airframe/WingLights","wing_hardware")
    for s, hand, nav in ((-1,"Left","NavRed"),(1,"Right","NavGreen")):
        tip_lens(assembly,part,np.array([s*5.478,*wd.survey.lamp]),s*X,hand,nav)


def build(assembly):
    assembly.write()
    aerials(assembly)
    boarding(assembly)
    # Keep the flange hardware on the probe seat measured in 0432–0434.
    airframe_hardware.pitot_probe(assembly, assembly.stage, survey.jig([*wd.survey.pitot_xy,0])[:2], surveyed=True)
    airframe_hardware.stall_warning(assembly, assembly.stage, 91.25 * INCH, z=survey.jig(survey.surface(91.25*INCH,0))[2]-.012)
    ports(assembly, Cast(assembly.meshes["Airframe/HighWingTrim"], 2))
    tail_hinges(assembly)
    for side in (-1, 1):
        undercarriage.brakes(assembly, side)
        undercarriage.weathered_main(assembly, side)


def install_receiver(assembly):
    """Seat the warning, receiver and skirt together on the finished cone."""
    part = assembly.group("Airframe", "cabin_exterior")
    hardware = assembly.group("Airframe/AntennaHardware", "cabin_exterior")
    dorsal_receiver(part, hardware, Cast(assembly.meshes["Airframe/TailCone"], 2))


def rudder_drive(assembly):
    """Visible lower horn, pin and short cable runs in the installed frame."""
    fixed = assembly.group("Airframe/TailServices", "cabin_exterior")
    moving = assembly.group("ControlSurfaces/Rudder", "rudder")
    pivot = np.asarray(assembly.stage.GetPrimAtPath(
        "/C172/ControlSurfaces/Rudder").GetAttribute("xformOp:translate").Get())
    # Keep the two fairleads. Place the clevis on the tangent to the
    # pin circle through the fairlead, in the plane normal to the post.
    # The 34 mm link clears the 17 deg 44 min travel at either end.
    from skin_post import POST, AXIS
    tangent = np.cross(AXIS, X)
    for side in (-1, 1):
        out = side*X
        hole = .059*out-4.633*Y+.221*Z
        run = .034
        depth = (hole-POST)@tangent-run
        radius = (.059+np.sqrt(.059**2+4*depth*run))*.5
        pin = hole-run*tangent+(radius-.059)*out
        start = pin-pivot
        direction = unit(hole-pin)
        fixed("DoorSeal", "CableFairlead").revolve(hole, out, [
            (-.003,.008),(.002,.008),(.003,.0065),(.003,.004),(-.003,.004)],12,True)
        wire = fixed("OldZinc","CableWire")
        wire.bar(hole+.009*direction,pin+.021*direction,.00175,8)
        wire.bar(pin+.026*direction,pin+.020*direction,.0032,10)
        fixed("DullAlloy","CableSleeve").bar(pin+.021*direction,pin-.021*direction,.0024,10)
        arm = moving("Forging","RudderHorn")
        # Fold the two cheeks out of the lower slot around a single fork.
        for dz in (-.004,.004):
            stations = [(21,-4833,207,13),(36,-4815,209,15),(54,-4761,215,12),
                        (58,-4690,210,10),(1000*radius,1000*pin[1]+5,1000*pin[2],9)]
            rows = []
            for x,y,z,w in stations:
                point = .001*(out*x+Y*y+Z*z)+dz*Z-pivot
                rows.append([point+.001*(s*w*X+h*Z) for s,h in
                             ((-.5,-1),(-.5,1),(.5,1),(.5,-1))])
            arm.loft(rows)
        moving("DullAlloy","Shank").bar(start-.006*Z,start+.006*Z,.0043,12)
        moving("OldZinc","ClevisBolts").bar(start+.006*Z,start+.009*Z,.0053,6)

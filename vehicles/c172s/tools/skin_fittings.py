"""Re-seat the outside equipment on the new plating. No poses copied from a render."""

import numpy as np
import wings
import antennas
import airframe_hardware
import exterior

from surfaces import X, Y, Z, circle, unit
from skin_mesh import Cast, joint, pierce, stud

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
        antennas.communication(part, hw, wing, side, name, reach=0.402, rise=0.298)
        antennas.navigation(part, hw, fin, side, label)
    antennas.gps_and_oat(part, hw, roof)
    antennas.dorsal_elt(part, hw, cone)
    antennas.belly_antennas(part, hw, exterior.Skin(assembly.stage, ["GearStruts", "TailCone"], 2))
    p = np.array([0, -5.30, GROUND_Z + 107 * INCH])
    part("WhitePaint", "BeaconFoot").revolve(
        p, Z, [(-0.082, 0.032), (-0.043, 0.031), (-0.039, 0.026)], 20
    )
    assembly.group("Airframe", "beacon_light")("NavRed", "BeaconLight").revolve(
        p, Z, [(-0.04, 0.025), (-0.008, 0.025), (-0.002, 0.021), (0, 0.013)], 24
    )


def supports(assembly, side, hand, wing):
    """Teardrop strut, flared cuffs and a stepped spring cover in the axle frame."""
    root = np.array([0.497 * side, 0.468, -0.612])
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
    end = np.array(main_axle(side)) - side * 0.132 * X
    spring = assembly.group("Airframe", "spring_" + hand.lower())("WhitePaint", "MainGearLeg" + hand)
    assembly.origins["Airframe/MainGearLeg" + hand] = end
    center = np.array([side * 0.486, -0.418, -0.654])
    rings = []
    for t, w, h in [
        (-0.054, 0.226, 0.127),
        (0, 0.22, 0.115),
        (0.035, 0.195, 0.095),
        (0.09, 0.159, 0.072),
        (0.16, 0.155, 0.069),
        (0.31, 0.148, 0.065),
        (0.5, 0.141, 0.062),
        (0.69, 0.134, 0.06),
        (0.82, 0.129, 0.058),
        (0.9, 0.121, 0.055),
        (0.93, 0.118, 0.054),
        (0.975, 0.096, 0.054),
        (1, 0.083, 0.057),
    ]:
        rings.append(
            (end - center) * (t - 1)
            + np.outer(0.5 * w * c, Y)
            + np.outer(side * 0.5 * h * s * (1 + 0.22 * c), Z)
        )
    spring.loft(rings)
    layer = assembly.group("Airframe/ExteriorHardware", "gear_struts")
    layer("Enamel").sweep(
        center + np.outer([-0.08, -0.03, 0, 0.036, 0.065], unit(end - center)),
        [1.66, 1.63, 1.5, 1.3, 1.15],
        Y,
        section=section * [1, 1.6],
    )
    for t in (0.06, 0.87):
        stud(spring, (end - center) * (t - 1) + 0.031 * Z, Z, 0.004)


def boarding(assembly):
    door = Cast(assembly.meshes["Airframe/CabinStripe"])
    wall = Cast(assembly.meshes["Airframe/CabinWhite"])
    part = assembly.group("Airframe/Doors", "cabin_exterior")
    hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    for s in (-1, 1):
        n = s * X
        p = door.point((-0.386, 0.028), s, 0.002)
        part("DoorSeal").box(p, (0.007, 0.131, 0.032), 0.003, 2)
        part("Brushed").box(p + 0.006 * n, (0.009, 0.109, 0.019), 0.004, 3, bevel=0.002)
        part("Brushed").bar(p + 0.042 * Y, p + 0.042 * Y + 0.013 * n, 0.013, 12)
        stud(part("Oxide"), door.point((-0.293, 0.032), s), n, 0.010)
        for y, z in ((0.365, 0.043), (0.397, -0.413)):
            hinge = np.array([0.535 * s, y, z])
            part("WhitePaint").box(hinge - 0.028 * Y, (0.013, 0.131, 0.026), 0.005, 2)
            for dz in (-0.017, 0, 0.017):
                part("WhitePaint").bar(
                    hinge + 0.007 * n + (dz - 0.007) * Z, hinge + 0.007 * n + (dz + 0.007) * Z, 0.008, 10
                )
            part("Chrome").bar(hinge + 0.007 * n - 0.027 * Z, hinge + 0.007 * n + 0.027 * Z, 0.004, 8)
        p = wall.point((0.707, -0.54), s)
        hw("WhitePaint").box(p + 0.032 * n, (0.092, 0.137, 0.009), 0.004, 2)
        hw("HardRubber").box(p + 0.04 * n + 0.005 * Z, (0.072, 0.128, 0.003), 0.001, 2)
        hw("Brushed").box(p - 0.019 * Z, (0.012, 0.13, 0.05), 0.004, 2)
    for y, r in ((-1.666, 0.009), (-1.635, 0.016), (-1.605, 0.008)):
        stud(hw("Brushed"), door.point((y, -0.344), -1), -X, r)
    p = door.point((-1.602, -0.344), -1, 0.003)
    hw("Chrome").bar(p, p - 0.018 * X - 0.012 * Y - 0.024 * Z, 0.0045, 8)
    for z in (-0.134, -0.399):
        p = door.point((-1.29, z), -1)
        hw("WhitePaint").bar(p - 0.034 * Z, p + 0.034 * Z, 0.006, 10)
        hw("Chrome").bar(p - 0.037 * Z, p + 0.037 * Z, 0.0032, 8)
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


def ports(assembly, wing):
    hw = assembly.group("Airframe/WingServices", "wing_hardware")
    base = assembly.meshes["Airframe/HighWingTrim"]
    skin = Cast(base, 2)
    a, b = circle(20)
    for s, hand in ((-1, "Left"), (1, "Right")):
        supports(assembly, s, hand, wing)
        wings.fresh_air_scoop(assembly.stage, hw, s)
        tie(hw, wing.point((s * 2.555, 0.17), -1), Y)
        for x, y in ((0.89, -0.34), (1.91, -0.41), (2.93, -0.32), (3.61, -0.42), (4.55, -0.38)):
            uv = [s * x, y]
            rings = [
                np.array([skin.point(uv + r * q, -1) for q in np.stack((a, b), 1)])
                for r in (0.068, 0.066)
            ]
            pierce(base, uv, 0.077, 2, -1, rings[0])
            joint(hw("Seam"), *rings, -Z)
            hw("Enamel").cap(rings[1][::-1])
            for i in (0, 7, 14):
                stud(hw("Fasteners"), skin.point(uv + 0.055 * np.array([a[i], b[i]]), -1), -Z, 0.0039)
        for x, y in ((0.95, 0.14), (1.78, 0.14), (0.82, -0.46), (1.48, -0.46), (2.16, -0.44)):
            p = wing.point((s * x, y), -1)
            hw("Brass").bar(p + 0.002 * Z, p - 0.006 * Z, 0.009, 8)
            hw("Oxide").bar(p, p - 0.009 * Z, 0.004, 6)
        cap = wing.point((s * 1.51, -0.1), 1)
        hw("Brushed").bar(cap - 0.005 * Z, cap + 0.003 * Z, 0.051, 20)
        hw("FuelCapRed").revolve(cap, Z, [(0.002, 0.043), (0.009, 0.043), (0.012, 0.039)], 20)
        hw("Chrome").box(cap + 0.015 * Z, (0.017, 0.063, 0.009), 0.004, 2)
        for x in (0.97, 2.156, 2.82, 3.74, 4.96):
            y = -0.838 if x < 2.58 else -0.636
            p = wing.point((s * x, y), -1)
            hw("Enamel").box(p + 0.033 * Y, (0.027, 0.081, 0.026), 0.008, 2)
            hw("Forging").bar(p + 0.06 * Y, p - 0.007 * Y, 0.007, 8)
            axis = np.array([s * x, -0.885, 0.68] if x < 2.58 else [s * x, -0.71, 0.74])
            hw("Forging").bar(p + 0.016 * Y, axis, 0.006, 7)


def tail_hinges(assembly):
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    for x in (-1.368, -0.413, 0.413, 1.368):
        p = np.array([x, -4.85, -0.22])
        hw("Forging").bar(p + 0.056 * Y, p, 0.009, 8)
    for z in (-0.27, 0.38, 1.099):
        p = np.array([0, -4.86 - (z + 0.447) * 0.261309 / 0.965255, z])
        hw("Forging").bar(p + 0.054 * Y, p, 0.011, 8)


def lamps(assembly):
    wing = assembly.meshes["Airframe/HighWingTrim"]
    part = assembly.group("Airframe/WingLights", "wing_hardware")
    skin = Cast(wing, 0)
    for s, hand, nav in ((-1, "Left", "NavRed"), (1, "Right", "NavGreen")):
        p = skin.point((0.198, 0.786), s)
        n = s * X
        part("WhitePaint").box(p - 0.005 * n, (0.033, 0.163, 0.053), 0.015, 4, bevel=0.005)
        part("Chrome").box(p + 0.011 * n, (0.007, 0.126, 0.042), 0.003, 2)
        for label, mat, role, dy in [
            ("NavLight", nav, "cabin_exterior", 0.026),
            ("Strobe", "LensClear", "beacon_light", -0.025),
        ]:
            lamp = assembly.group("Airframe", role)(mat, label + hand)
            lamp.revolve(
                p + 0.009 * n + dy * Y,
                n,
                [(0, 0.017), (0.008, 0.018), (0.016, 0.014), (0.019, 0.006)],
                16,
            )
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
    exterior.grab_handles(assembly)
    boarding(assembly)
    airframe_hardware.pitot_probe(assembly, assembly.stage)
    airframe_hardware.fuel_vent_tube(assembly, assembly.stage)
    airframe_hardware.stall_warning(assembly, assembly.stage)
    ports(assembly, Cast(assembly.meshes["Airframe/HighWingTrim"], 2))
    lamps(assembly)
    tail_hinges(assembly)

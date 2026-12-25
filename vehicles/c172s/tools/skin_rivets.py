"""Fastener runs and overlapping skins, registered in the local frame of each host."""

import numpy as np
from wing_data import CONTROLS, TIP_STATION, spars
from skin_mesh import Cast, Fasteners, grid, pierce, joint, stud
from skin_foils import BREAK, wing_edges, wing_control, stamps, fin_aft
from surfaces import Y, X, circle, Mesh
from wings import PITOT_PORTS
from airframe_map import RIBS, fs, ws
from stations import STRUT_X, STRUT_Y


def run(heads, host, side, start, end, pitch=0.035):
    for uv in np.linspace(start, end, round(np.linalg.norm(np.subtract(end, start)) / pitch) + 1):
        if host.axis == 2 and side < 0 and any(np.linalg.norm(uv - c) < 0.084 for c in PITOT_PORTS):
            continue  # Removable pitot inspection disc, secured with three screws.
        if host.axis == 2 and side > 0 and np.hypot(abs(uv[0])-1.51,uv[1]+.1) < .055:
            continue
        if host.axis == 2 and side < 0:
            if ((abs(uv[0]) - STRUT_X) / .083)**2 + ((uv[1] - STRUT_Y) / .133)**2 < 1:
                continue
        p, n = host.seat(uv, side)
        if n[host.axis] * side <= 0:
            raise ValueError(f"fastener on far face at {uv}")
        heads.head(p, n)


def lap(mesh, host, side, start, end, scale=1.0, step=.048):
    """The lifted edge of a sheet. Stay just above the paint across a splice."""
    delta = np.subtract(end, start)
    length = np.linalg.norm(delta)
    across = delta[::-1] * [-1, 1] / length
    offsets = np.linspace(start, end, max(2, round(length / step) + 1))
    rows = [
        [host.point(uv + scale * d * across, side, scale * h) for uv in offsets]
        for d, h in ((0, -0.00022), (0, 0.00114), (0.0012, 0.00114), (0.0025, 0.00024))
    ]
    grid(mesh, rows, side < 0)


def tail_ports(assembly):
    base = assembly.meshes["Airframe/TailCone"]
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    skin = Cast(base)
    center = [-4.0732, -0.1174]
    radial = np.stack(circle(40), 1)
    for side in (-1, 1):
        outer, inner = [
            np.array([skin.point(center + r * q, side) for q in radial]) for r in (0.0691, 0.0684)
        ]
        pierce(base, center, 0.085, 0, side, outer, window=lambda q: q[:, :, 0].mean(1) * side > 0)
        joint(hw("Seam"), outer, inner, side * X)
        hw("Enamel").cap(inner[::side])
        # Bolt triangle is clocked, with its forward screw above the centreline.
        for q in ((-4.0162, -.1084), (-4.1128, -.0786), (-4.0895, -.1725)):
            p, n = skin.seat(q, side)
            stud(hw("Fasteners"), p, n, 0.005)
    # Blank anodised ID plate under the port inspection cover in 0469.
    corners = np.array([[-4.0802, -.2067], [-4.2023, -.2081],
                        [-4.2014, -.2568], [-4.0778, -.2497]])
    loops = [np.array([skin.point(q, -1, h) for q in corners]) for h in (-0.001, 0.0014)]
    hw("Heat", "IdentificationPlate").loft([loop[::-1] for loop in loops])
    for q in 0.90 * corners + 0.10 * corners.mean(0):
        stud(hw("Brushed"), skin.point(q, -1, 0.0014), -X, 0.0023)


def frame_buttons(heads, wall, side):
    """Measured Y/Z in mm. Keep the short pitches either side of the jamb.

    Broadside 0435 gives the port starts. Use 0457 with 0458 for the opposite
    cheek, and 0446 with 0466 for the two pitches on the baggage frame.
    """
    rows = [
        [(755.6, 177.6), (757.5, 143.9), (759.2, 111.1), (765.4, 84.8),
         (767.6, 26.2), (769, -1), (770.1, -41.1), (766.9, -72.7),
         (762.5, -101.6), (756.8, -129.3), (752.3, -158.5), (745.2, -195.8),
         (737.3, -232.3), (730.4, -269.1)] if side < 0 else
        [(755.6, 177.6), (757.5, 143.9), (759.2, 111.1), (765.4, 84.8),
         (767.6, 26.2), (769, -1), (770.1, -41.1), (763.6, -65.1), (759.8, -100.0),
         (754.4, -127.3), (754, -156.5), (748.9, -193.1), (743, -230.6), (734, -265.7)],
        [(520.1, -14.7), (516, -42.8), (512.8, -71.8), (508.4, -102.1)],
        [(936.3, 94.5), (902.8, 91.8), (868.9, 89.7), (834.5, 88.4),
         (799.8, 86.5),],
        [(939.4, 37.3), (905.6, 35.6), (871, 33), (836.7, 31.1),
         (802.4, 29.4),],
        [(974.5, -138.2), (928, -131.2), (880.3, -125.8), (832.5, -119.1),
         (785.3, -114.2)] if side < 0 else
        np.linspace((967.0, -134.8), (785.3, -105.1), 5),
        np.linspace((669.8, 195.4), (498.4, 174.6), 6) if side < 0 else
        [(666.9, 191.1), (631.3, 185.8), (597.5, 181.6), (563.8, 178),
         (529.2, 175.2), (495, 171.4),],
        [(503.9, 90.5), (479.6, 89), (445.9, 87.2),],
    ]
    if side < 0:
        rows.extend([
            [(1066.1, 288.4), (1073.5, 263.7), (1078.3, 233.2), (1080.6, 202.2),
             (1082.3, 166.4), (1082.6, 129.8), (1085.7, 97), (1083.8, 63.6), (1085.2, 47.8)],
            [(1057.4, 267.5), (1061.7, 237.4), (1067, 206.3), (1068.3, 170.4),
             (1067.2, 134.7), (1066.5, 98.2), (1067.9, 44.8)],
            [(1037.5, 94.9), (1014.7, 93.2), (977.8, 90.4)],
            [(733.5, 82.7), (700.9, 81.1), (667.6, 79.5), (635.3, 77.2),
             (602.9, 76), (570.6, 74.4), (538.9, 72.5), (506.8, 70.6),
             (487.5, 69.1), (469, 67.8), (450.8, 66.5),],
            [(736.3, 24.9), (705.1, 22.3), (673.4, 20.7), (642.7, 18.3),
             (610.5, 17.5), (579, 15.8), (548.8, 13.9), (518.3, 12.1),
             (498.1, 11.2), (479.2, 9.9), (460, 8.6),],
            np.linspace((716.8, -159.5), (539.5, -173.3), 6),
            [(-1294.7, -8.7), (-1291.8, -36.6), (-1291.3, -59.2), (-1290.2, -79),
             (-1289.4, -101.8), (-1289.7, -140.8), (-1292.2, -180.2), (-1293.2, -217.6),
             (-1295.4, -254.9), (-1297.6, -289.1), (-1299.4, -323.4),],
            [(-1249.6, -6), (-1276.4, -32.2), (-1275.1, -55.5), (-1271.2, -90.3),
             (-1254.5, -123.1), (-1271.9, -143.2), (-1274, -155), (-1273.6, -191.2),
             (-1273.7, -227.3), (-1275.7, -263.3), (-1278.9, -294.2), (-1280, -326.8),
             (-1280.9, -357.3), (-1285.2, -382.9), (-1288.3, -404.5),],
            [(-1748.5, -29.1), (-1746.9, -62.9), (-1748.3, -98.2), (-1746.6, -132.4),
             (-1744.7, -166.3), (-1742.8, -200.6), (-1740.6, -233.8), (-1738.5, -265.4),
             (-1735.9, -295.8), (-1733.2, -325.1), (-1730, -349.1), (-1727.7, -374.9),
             (-1724.9, -396.6), (-1723.4, -418.1),],
        ])
    else:
        rows.extend([
            [(735.3, 86.4), (701.9, 83.8), (669.8, 81.7), (636.1, 79.2),
             (603.8, 77.5), (570.6, 75.4), (538.1, 73), (506.2, 71),
             (486.6, 69), (467, 67.4), (448.3, 66.5),],
            [(736.9, 28.7), (706.1, 26), (674.8, 24.4), (642.9, 21.6),
             (610.3, 19.3), (578.3, 17.5), (546.5, 14.5), (515.9, 12.2),
             (494.7, 10.3), (474, 9.1), (454.9, 7.3),],
            np.linspace((720.8, -158.2), (541.2, -173.4), 6),
        ])
    # Project the three views of the jamb onto one developed row.
    # Button pitch shortens between the stringer and the lower hinge.
    rows.append([(471.2, -23.4), (476.8, -54.8), (484.8, -85.5), (491.9, -116.9),
                 (498.5, -146.5), (504.3, -176.8), (509.2, -201), (514.2, -226.2),
                 (519.6, -250.3)] if side < 0 else
                [(470.7, -22.6), (475.4, -53.5), (484.1, -85.2), (489.2, -116.2),
                 (493.5, -147.4), (499, -178.8), (504.7, -202), (510.1, -226.5),
                 (515.8, -250.8)])
    for row in rows:
        for y, z in row:
            # Follow the two stringers through the change of section
            # at the cheek lap. Stations are shared by top and bottom.
            if 440 <= y <= 940 and 5 <= z < 100:
                stations = [440, 515, 635, 728, 810, 870, 940]
                if side < 0:
                    dy = [5, 4.9, 4.6, 2.3, .5, .5, 2.8]
                    dz = [4.5, 4.8, 4.9, 4.6, 1.1, -1.9, -5.3]
                else:
                    dy = [8, 7, 1, -3, -5.5, -8.1, -9.5]
                    dz = [5, 4.5, -.4, -2.7, -2.3, -4, -6]
                z += np.interp(y, stations, dz)
                y += np.interp(y, stations, dy)
            # The cheeks have broad, light rims on the dark ribbons.
            # The smaller buttons above the splice keep a narrower lip.
            radius = .00395 if 450 < y < 1000 and -290 < z < 0 else .00315
            heads.head(*wall.seat(np.array([y, z]) * 0.001, side), radius if y > 0 else .00232)


def baggage_frame(heads, wall, seams):
    """The pressed door leaf is smooth. Both rows of buttons belong to the frame."""
    # 0446 upper doubler and sill, 0466 aft lap. The bottom pitches
    # shorten around the hinge reinforcement. Values in millimetres.
    rows = [
        [(-1323, 26.2), (-1356.3, 24.3), (-1389, 22.6), (-1429.1, 20.9),
         (-1468.5, 20.3), (-1508.3, 18.1), (-1547.9, 17.1), (-1588.6, 15.6),
         (-1628.4, 14.5), (-1677.7, 12.9), (-1717.8, 12.2), (-1744.4, 10.6),
         (-1779, 8.4), (-1820.8, 8.2)],
        [(-1769, -348.5), (-1809, -348), (-1849, -348)],
        [(-1211.9, -356.3), (-1247.3, -356.7), (-1282.9, -356.7), (-1301.9, -355.1)],
        [(-1311.6, -439.5), (-1315.9, -459.4), (-1321.8, -474.9)],
        [(-1719.3, -443.5), (-1718.9, -453.7), (-1718, -470.1)],
        [(-1772.6, -86.3), (-1800.4, -68.7), (-1765, -24.6)],
        [(-1788, 34.5), (-1801.3, 74.1)],
        [(-1596.3, 110.0), (-1618.6, 80.7), (-1644, 56.8), (-1669, 35)],
    ]
    for row in rows:
        for yz in row:
            heads.head(*wall.seat(np.array(yz) * 0.001, -1))
    for a, b in [
        ((-1.721, -0.356), (-1.859, -0.355)),
        ((-1.302, -0.362), (-0.678, -0.365)),
        ((-1.740, -0.105), (-1.755, -0.105)),
        ((-1.757, -0.105), (-1.8585, -0.047)),
        ((-1.708, -0.434), (-1.730, -0.434)),
        ((-1.730, -0.437), (-1.728, -0.475)),
    ]:
        lap(seams, wall, -1, a, b)


def cheek_hatch(host, heads, seams):
    """The small starboard access plate straddles the red ribbon in 0457/58."""
    seam = np.array([(858, -21), (863.9, -2.7), (875.6, 5.4), (922, 8.4),
                     (937.2, 4.7), (944.4, -7.3), (950.4, -62.3), (946.4, -77),
                     (936, -85), (882.8, -90.2), (869.1, -84.5), (862.8, -68.9)]) * .001
    # Both views put the plate and its dimpled border forward of the
    # original stations. Keep the ribbon continuous across the joint.
    shift = np.array([.0059, -.0019])
    seam += shift
    for a, b in zip(seam, np.roll(seam, -1, axis=0)):
        lap(seams, host, 1, a, b, scale=.79)
    for p in [(864.5, -88.7), (889.8, -95.7), (924.2, -94.6), (951.6, -84.3),
              (853, -60.5), (850.2, -26.3), (855.4, 3.1), (878.7, 12.8), (913.1, 14.1),
              (941.4, 8.5), (953.9, -19.9), (957.4, -53.8)]:
        heads.head(*host.seat(.001 * np.array(p) + shift, 1), .00365)


def fuselage(assembly):
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "cabin_exterior")
    tail = Cast(meshes["Airframe/TailCone"])
    cheek = Mesh()
    for name in ("CabinWhite", "NoseCowlingWhite"):
        m = meshes["Airframe/" + name]
        cheek.add(np.vstack(m.points), np.vstack(m.faces), np.vstack(m.normals))
    wall = Cast(cheek)
    doors = Cast(meshes["Airframe/CabinStripe"])
    belly = Cast(meshes["Airframe/GearStruts"], 2)
    aft = Fasteners(part("Rivet", "Cone"))
    frames = Fasteners(part("Rivet", "Frames"))
    panels = Fasteners(part("Rivet", "Doors"))
    keel = Fasteners(part("Rivet", "Belly"))
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    cheek_hatch(wall, frames, seams)
    for side in (-1, 1):
        # The cover in 0469 sits between two close parallel lines of heads.
        run(aft, tail, side, (-3.9781, -.04197), (-4.1425, -.04568), .041)
        run(aft, tail, side, (-3.9914, -.18774), (-4.1908, -.19113), .040)
        for a, b in [((-1.883, .071), (-3.9781, -.04197)), ((-3.9781, -.04197), (-4.36, -.046)),
                     ((-1.883, -.348), (-4.368, -.303))]:
            if a[0] != -3.9781:
                run(aft, tail, side, a, b)
            gap = .0020 if a[0] == -3.9781 else .009
            lap(seams, tail, side, np.subtract(a, [0, gap]), np.subtract(b, [0, gap]))
        frame_buttons(frames, wall, side)
        # Follow the splice below the lower stringer, then turn up at the doubler.
        end = (1.082, .032) if side < 0 else (1.082, .028)
        lap(seams, wall, side, (.453, .003), end)
        lap(seams, wall, side, (.754, .015), (.745, .184))
        run(frames, wall, side, (0.970, .041), (1.064, .046), .033)
        if side > 0:
            run(frames, wall, side, (0.970, .101), (1.064, .106), .033)
        run(frames, wall, side, (1.077, -0.43), (1.077, 0.001), 0.034)
        run(frames, wall, side, (0.528, -0.431), (0.513, -0.319), 0.029)
        run(frames, wall, side, (0.419, 0.171), (0.393, 0.319), 0.027)
        run(frames, wall, side, (0.455, 0.191), (0.412, 0.332), 0.032)
        run(frames, wall, side, (0.965, -0.394), (0.571, -0.392), 0.033)
        # Post and three staggered runs along the quarter-light doubler in 0435.
        run(frames, wall, side, (-.604, .097), (-1.210, .057), .029)
        run(frames, wall, side, (-.617, .069), (-1.225, .036), .033)
        run(frames, wall, side, (-.604, .040), (-1.265, .019), .031)
        lap(seams, wall, side, (-.553, .031), (-1.265, .011), .68)
        if side > 0:
            run(frames, wall, side, (-1.78, 0.023), (-1.30, 0.018))
        else:
            baggage_frame(frames, wall, seams)
        run(panels, doors, side, (0.472, -0.353), (0.424, 0.032), 0.036)
        run(panels, doors, side, (-0.523, -0.352), (-0.523, 0.018), 0.031)
        run(panels, doors, side, (-0.46, -0.387), (0.416, -0.387), 0.033)
        run(panels, doors, side, (-0.515, -0.331), (0.461, -0.331), 0.035)
        for x in (0.022, 0.148, 0.417):
            run(keel, belly, -1, (x * side, -1.79), (x * side, 1.044), 0.038)
        lap(seams, belly, -1, (0.014 * side, -1.79), (0.014 * side, 1.044))
        run(keel, belly, -1, (0.29 * side, -1.79), (0.29 * side, 1.044), 0.048)
    hardware = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    stud(hardware("Fasteners"), *wall.seat((-1.7692, -0.1797), -1))
    # Exposed shoulder and drive below the glazing in 0467. The removable
    # triangular tab present in 0446 does not belong to the fixed doubler.
    p, n = wall.seat((-1.6701, 0.0827), -1)
    hardware("Oxide").revolve(p, n, [(-0.002, 0.007), (0.0009, 0.007), (0.0015, 0.006)], 24)
    stud(hardware("Fasteners"), p + 0.0009 * n, n, 0.0056)
    cheeks = Cast(meshes["Airframe/NoseCowlingWhite"])
    lower = Cast(meshes["Airframe/NoseCowlingStripe"])
    for side in (-1, 1):
        for y in (1.051, 1.082):
            run(frames, cheeks, side, (y, 0.043), (y, 0.277), 0.034)
        run(frames, lower, side, (1.135, -0.403), (1.135, -0.136), 0.034)
        run(frames, lower, side, (1.131, -0.129), (1.283, -0.129), 0.036)
        run(frames, lower, side, (1.127, -0.375), (1.338, -0.375), 0.035)


def hinge_return(group, side):
    """Recessed dark return and overlapping white lip at the swept fin joint."""
    shadow = group("DoorSeal", "HingeWeb")
    edge = group("WhitePaint", "HingeHem")
    # Leave the three bearing lugs exposed. The flexible strip ends
    # behind the rolled nose. Only the light outer hem reaches the face.
    for low, high in ((-.175, -.062), (-.019, .641), (.689, 1.183), (1.228, 1.296)):
        rows = []
        hem = []
        for z in np.linspace(low, high, int((high - low) / .036) + 3):
            y = fin_aft(z)
            d = np.interp(z, [-.16, .15, .65, 1.18, 1.3], [.003, .006, .009, .014, .012])
            rows.append([(side * x, y + t, z) for x, t in
                         ((.024, .012), (.022, -.002), (.012, -d-.004), (0, -d-.005))])
            if z >= .024:
                hem.append([(side * x, y + t, z) for x, t in
                            ((.0321, .007), (.0325, .003), (.0325, -d-.015), (.0318, -d-.016))])
        grid(shadow, rows, side > 0)
        if hem:
            grid(edge, hem, side > 0)


def cap_hardware(assembly, fin):
    """Upper seam, mounts and the two rows of dimpled fasteners in 0448/0452."""
    from skin_foils import RUDDER
    group = assembly.group("Airframe/TailServices", "cabin_exterior")
    moving = assembly.group("ControlSurfaces/Rudder", "rudder")
    rudder = Cast(assembly.meshes["ControlSurfaces/Rudder/Surface"])
    for side in (-1, 1):
        # Narrow rolled splice at the aft end of the fixed spar fairing.
        flange = group("LapEdge", "SparFlange")
        lap(flange, fin, side, (-5.402, 1.301), (-5.435, 1.382), 1.3)
        lap(group("Seam", "FinCapSeam"), fin, side, (-5.123, 1.300), (-5.404, 1.286))
        lap(moving("Seam", "CapSeam"), rudder, side,
            np.array([-5.448, 1.307]) - RUDDER[1:], np.array([-5.885, 1.285]) - RUDDER[1:])
        lap(moving("LapEdge", "CapFold"), rudder, side,
            np.array([-5.472, 1.307]) - RUDDER[1:], np.array([-5.504, 1.387]) - RUDDER[1:])
        for yz in [(-5.3853, 1.3017), (-5.3079, 1.3018), (-5.2449, 1.3024),
                   (-5.146, 1.303), (-5.4364, 1.3687)]:
            stud(group("Fasteners", "FinBolts"), *fin.seat(yz, side), 0.0055)
        for yz in [(-5.4811, 1.319), (-5.5754, 1.317), (-5.6958, 1.314),
                   (-5.7963, 1.311), (-5.5049, 1.3578)]:
            stud(moving("Fasteners", "CapBolts"), *rudder.seat(yz - RUDDER[1:], side), 0.0055)
        for yz in [(-4.321, 0.355), (-4.365, 0.3835), (-4.399, 0.419), (-4.438, 0.455)]:
            stud(group("Fasteners", "FilletBolts"), *fin.seat(yz, side), 0.0048)
        seam = group("Seam", "DorsalSeam")
        for start, end in [
            ((-4.305, 0.050), (-4.316, 0.321)), ((-4.316, 0.321), (-4.461, 0.459)),
            ((-4.461, 0.459), (-4.437, 0.512)), ((-4.306, 0.050), (-5.294, 1.283)),
        ]:
            lap(seam, fin, side, start, end)
        # Low flange over the tail cone and the last screw at its aft end.
        for start, end in [((-4.305, .050), (-4.565, .013)),
                           ((-4.565, .013), (-4.869, -.034))]:
            lap(seam, fin, side, start, end, 1.25)
        for yz in [(-4.565, .018), (-4.851, -.026)]:
            stud(group("Fasteners", "FilletBolts"), *fin.seat(yz, side), .0046)
        hinge_return(group, side)
        heads = Fasteners(moving("Rivet", "Pressings"))
        # The circular nose skin laps the rudder sheet aft of the pushrod.
        for a, b in ((-.4, -.214), (-.214, -.060), (-.060, .12)):
            lap(moving("Seam", "NoseSeam"), rudder, side,
                np.array([fin_aft(a) - .093, a]) - RUDDER[1:],
                np.array([fin_aft(b) - .093, b]) - RUDDER[1:])
        for z in np.linspace(-.396, -.18, 8):
            heads.head(*rudder.seat((fin_aft(z) - .079, z) - RUDDER[1:], side))
        for z in np.linspace(-0.16, 1.19, 39):
            heads.head(*rudder.seat((fin_aft(z) - 0.066, z) - RUDDER[1:], side))


def spar_splices(part, wing, heads, s):
    """Rear spar lap, chordwise doublers and button rows visible in 0444 and 0455."""
    edge = part("LapEdge", "SparLaps")
    # Four dark fasteners on the upper doubler just outboard of the flap.
    for x in np.linspace(2.615, 2.692, 4):
        stud(part("BrakeSteel", "DoublerScrews"), *wing.seat((s * x, -.653), 1), .005)
    # The chordwise edge that ends at the four screws is distinct
    # from the spanwise rear spar splice (0443–45).
    lap(edge, wing, 1, (s * BREAK + .002, -.832), (s * BREAK + .003, -.651))
    for x1, y1, x2, y2 in spars.upper_splices_xy:
        lap(edge, wing, 1, (s*x1, y1), (s*x2, y2))
    run(heads, wing, 1, (s * .762, -.549), (s * 1.24, -.558), .038)
    for a, b, flap in spars.rear_laps:
        def station(x, setback):
            return (s * x, wing_control(x, flap)[4] + setback)

        lap(edge, wing, 1, station(a, spars.rear_overlap), station(b, spars.rear_overlap))
        for setback in spars.rear_setbacks:
            run(heads, wing, 1, station(a, setback), station(b, setback), .036)
    for rib in RIBS[:-1]:
        x = ws(rib)
        y = wing_control(x, x <= BREAK)[4]
        if rib == spars.splice_ws or x == BREAK:
            sx = s * (x + spars.lap_dx)
            lap(edge, wing, 1, (sx, y + spars.lap_start_dy), (sx, spars.lap_end_y), step=.023)
        if y < -.64:
            run(heads, wing, 1, (s * x, y + .092), (s * x, -.565), .038)


def flight(assembly, base):
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "wing_hardware")
    wing = Cast(meshes["Airframe/HighWingTrim"], 2)
    fin = Cast(meshes["Airframe/Fin"])
    cap_hardware(assembly, fin)
    stab = Cast(meshes["Airframe/Stabilizer"], 2)
    for s, hand in ((-1, "Left"), (1, "Right")):
        heads = Fasteners(part("Rivet", "Wing" + hand))
        spar_splices(assembly.group("Airframe/WingServices", "wing_hardware"), wing, heads, s)
        inner, outer = spars.row_x
        for sign, y in spars.rows:
            run(heads, wing, sign, (inner * s, y), (outer * s, y), 0.041)
        for a, b, pitch in spars.lower_rear_runs:
            run(heads, wing, -1, (a*s, spars.lower_rear_y), (b*s, spars.lower_rear_y), pitch)
        for rib in RIBS:
            x = ws(rib)
            for sign in (-1, 1):
                run(heads, wing, sign, (s * x, spars.rib_y[0]), (s * x, spars.rib_y[1]), 0.042)
        joins = assembly.group("Airframe/WingServices", "wing_hardware")("LapEdge", "SparLaps")
        for face in (-1,1):
            for x,start,end in ((ws(spars.tank_ws), *spars.tank_y), (TIP_STATION, *spars.end_y)):
                # Interrupt the splice over the removable pitot disc.
                spans = ((start, end),)
                if face < 0 and s < 0 and x == ws(spars.tank_ws):
                    spans = ((start, .007), (.117, end))
                # The upper sheet laps 14 mm beyond the tank rib (POH plan).
                if face > 0 and x == ws(spars.tank_ws):
                    x += spars.tank_overlap
                for lo,hi in spans:
                    lap(joins,wing,face,(s*x,lo),(s*x,hi),.65,.024)
        lap(joins,wing,-1,(s*ws(spars.short_web_ws),-.637),(s*ws(spars.short_web_ws),-.513),.8)
        tail = Fasteners(part("Rivet", "Tail"))
        # Last spar row and short doublers. Ends seen above the clevis in 0474, 0476–77.
        stations = np.r_[np.arange(0.134, 0.490, 0.035), 0.499, 0.549,
                         np.arange(0.587, 0.790, 0.034), 0.813, 0.838,
                         np.arange(0.876, 1.427, 0.034), 1.435, 1.498, 1.525]
        for x in stations:
            tail.head(np.array([x * s, -4.8188 if x > 1.48 else -4.8175, -.1853]), np.array([0, 0, 1.]))
        for x in (0.45, 0.549, 1.523):
            tail.head(*stab.seat((x * s, -4.788), 1))
        for z in np.linspace(0.111, 1.296, 26):
            tail.head(*fin.seat((fin_aft(z) + 0.036, z), s))
        for y in (-4.775, -4.656, -4.482):
            run(tail, stab, -1, (0.226 * s, y), (1.467 * s, y), 0.036)
        # Continuous upper lap, running back from the cone to the tip.
        line = [stab.point((s*x, -4.273 - .120*x), 1, .00023)
                for x in np.linspace(.185, 1.533, 60)]
        parting = assembly.group("Airframe/TailServices", "cabin_exterior")
        parting("LapEdge", "StabilizerLap").sweep(line, .00065, Y, 6)
        for z in (0.195, 0.611, 1.158, 1.28):
            run(tail, fin, s, (fin_aft(z) + 0.055, z), (-4.266 - 0.722 * z, z), 0.034)
        for z in np.linspace(0.162, 1.29, 32):
            tail.head(*fin.seat((-4.288 - 0.80 * z, z), s))
        # The long pressings are integral with Surface. The end buttons remain under
        # the original Pressings path and follow that mesh through the whole throw.
        for name, (a, b, count) in CONTROLS.items():
            path = "ControlSurfaces/" + name + hand
            origin = np.asarray(
                base.GetPrimAtPath("/C172/" + path).GetAttribute("xformOp:translate").Get()
            )
            part_role = assembly.metadata[path + "/Surface"][1]
            buttons = Fasteners(assembly.group(path, part_role)("Rivet", "Pressings"))
            host = Cast(meshes[path + "/Surface"], 2)
            for x in stamps(a, b, count):
                uv = [x * s, wing_edges(x)[1] + 0.03] - origin[:2]
                for sign in (-1, 1):
                    buttons.head(*host.seat(uv, sign))
            for x in np.linspace(a + 0.017, b - 0.017, round((b - a) / 0.035)):
                for sign in (-1, 1):
                    front = wing_control(x, name == "Flap")[0]
                    for d in (0.01, 0.91 * (front - wing_edges(x)[1])):
                        buttons.head(*host.seat([x * s, wing_edges(x)[1] + d] - origin[:2], sign))


def window_doubler(assembly):
    """Single folded edge above the port baggage door, crossing three sheet meshes."""
    metal = Mesh()
    for key in ("CabinWhite", "CabinTrim", "TailCone"):
        batch = assembly.meshes["Airframe/" + key]
        metal.add(np.vstack(batch.points), np.vstack(batch.faces), np.vstack(batch.normals))
    side = Cast(metal)
    group = assembly.group("Airframe/Rivets", "cabin_exterior")
    heads = Fasteners(group("Rivet", "QuarterLight"))
    # 0467. The upper pitch follows the turn of the window and the
    # lower pitch shortens around the corner of the baggage opening.
    for row in (
        [(-1639, 118.5), (-1679, 123.2), (-1717, 132.5), (-1752, 145.8),
         (-1787, 157.9), (-1816, 173.7), (-1840, 187.3)],
        [(-1877, 189), (-1867, 175.6), (-1853, 157.8), (-1836, 136.1),
         (-1815, 113.4), (-1800.7, 74.8), (-1787.6, 34.9), (-1778.7, 9), (-1764.9, -23.8)],
        [(-1878, 40.6), (-1907, 4.3), (-1862.8, 8.3), (-1820.6, 8.7), (-1846, 95)],
    ):
        for uv in np.array(row) * .001:
            heads.head(*side.seat(uv, -1), .003)
    edge = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")("LapEdge", "QuarterLap")
    for row in (
        [(-1623, 98), (-1656, 107), (-1698, 119), (-1732, 128), (-1759, 137),
         (-1786, 146), (-1807, 156), (-1830, 170), (-1865, 186), (-1882, 185)],
        [(-1904, 213), (-1892, 197), (-1883, 184), (-1871, 166), (-1855, 140),
         (-1848.2, 114.5), (-1861, 77.4), (-1879, 51), (-1918, 19), (-1918, -5),
         (-1872, -31), (-1825, -52), (-1774, -82)],
        [(-1623, 98), (-1651, 69), (-1687, 41), (-1718, 26), (-1752, 20),
         (-1758, 16), (-1757, -6), (-1749, -8), (-1685, -3)],
    ):
        curve = np.array(row) * .001
        for a, b in zip(curve, curve[1:]):
            # Sample each short span where the skin rolls over the cant rail.
            for u, v in zip(np.linspace(a, b, 6), np.linspace(a, b, 6)[1:]):
                lap(edge, side, -1, u, v, scale=.34)


def build(assembly, base):
    window_doubler(assembly)
    tail_ports(assembly)
    fuselage(assembly)
    flight(assembly, base)


def factory_rows(assembly):
    """Seat bulkhead rows on the final skins, independent of adjacent sheet laps."""
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "cabin_exterior")
    rows = Fasteners(part("Rivet", "Bulkheads"))
    wall = Cast(meshes["Airframe/CabinWhite"])
    belly = Cast(meshes["Airframe/GearStruts"], 2)
    cone = Cast(meshes["Airframe/TailCone"])
    fin = Cast(meshes["Airframe/Fin"])
    for s in (-1, 1):
        # Continue above the circular access cover onto the dorsal skin.
        # This vertical break is distinct from the swept fin doubler and
        # from the aft edge of the fairing over the stabilizer.
        lap(assembly.group("Airframe/TailServices", "cabin_exterior")("LapEdge", "DorsalJoint"), fin, s,
            (fs(205.812), .514), (fs(205.812), .826), .82, .019)
        run(rows, fin, s, (fs(205.812), .538), (fs(205.812), .805))
        for station in (8.125, 27.03, 44., 56.70, 65.33, 80., 90., 108.):
            y = fs(station)
            for x in np.arange(.038, .397, .038):
                rows.head(*belly.seat((s*x, y), -1))
        # The door rear edge projects slightly behind its bulkhead. That
        # line is on the flange and must travel with the door.
        door = "Airframe/Doors/" + ("Left" if s < 0 else "Right")
        leaf = Cast(meshes[door + "/CabinStripe"])
        jamb = Fasteners(assembly.group(door, "cabin_exterior")("Rivet", "Rivets/Doors"))
        run(jamb, leaf, s, (fs(65.33), .043), (fs(65.33), .545), .032)
        for station, low, high in ((90, -.28, .14), (108, -.285, .116)):
            run(rows, wall, s, (fs(station), low), (fs(station), high))
        # The waterline crease belongs to the cone, not the sloping dorsal.
        lap(assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints"),
            cone, s, (-1.93, .461), (-4.64, .461), step=.022)
        for station, low, high in ((124, -.211, .077), (142, -.193, .438),
                                   (178, -.073, .427), (205.812, .100, .248),
                                   (228.687, .447, .475)):
            run(rows, cone, s, (fs(station), low), (fs(station), high))
    hardware = assembly.group("Airframe/TailServices", "cabin_exterior")
    p, n = cone.seat((fs(117.25), .164), -1)
    hardware("Brushed", "StaticRim").bar(p-.001*n, p+.001*n, .012, 16)
    hardware("Oxide", "StaticPort").bar(p, p+.0014*n, .002, 12)

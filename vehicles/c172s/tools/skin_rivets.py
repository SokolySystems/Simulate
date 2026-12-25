"""Fastener runs and overlapping skins, registered in the local frame of each host."""

import csv
from pathlib import Path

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
    marks = {}
    with (Path(__file__).resolve().parents[1] / "design/cone_features.csv").open() as stream:
        for row in csv.DictReader(stream):
            marks[row["id"]] = (int(row["side"]), .001 * np.array([
                float(row["y_mm"]), float(row["z_mm"])]))
    rivets = Fasteners(assembly.group("Airframe/Rivets", "cabin_exterior")("Rivet", "Cone"))
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    for side, uv in marks.values():
        rivets.head(*skin.seat(uv, side))
    for run_name in ("portUpper", "starUpper", "portLower", "starLower"):
        row = sorted((q[0], q[1] - .009, side) for key, (side, q) in marks.items()
                     if key.startswith(run_name + "."))
        for i in range(0, len(row) - 1, 6):
            start, stop = row[i], row[min(i + 6, len(row) - 1)]
            lap(seams, skin, start[2], start[:2], stop[:2])
    # The square and oblique views give different cover stations on the two sides.
    ports = {
        -1: ((-3.920, .335), ((-3.865, .337), (-3.955, .378), (-3.945, .277))),
        1: ((-3.982, .326), ((-3.925, .331), (-4.019, .368), (-3.990, .270))),
    }
    radial = np.stack(circle(40), 1)
    for side, (center, screws) in ports.items():
        outer, inner = [
            np.array([skin.point(center + r * q, side) for q in radial]) for r in (0.0691, 0.0684)
        ]
        pierce(base, center, 0.085, 0, side, outer, window=lambda q: q[:, :, 0].mean(1) * side > 0)
        joint(hw("Seam"), outer, inner, side * X)
        hw("Enamel").cap(inner[::side])
        # Bolt triangle is clocked, with its forward screw above the centreline.
        for q in screws:
            p, n = skin.seat(q, side)
            stud(hw("Fasteners"), p, n, 0.005)
    # Blank anodised ID plate under the port inspection cover in 0469.
    corners = np.array([[-3.943, .237], [-4.064, .252], [-4.071, .198], [-3.949, .189]])
    loops = [np.array([skin.point(q, -1, h) for q in corners]) for h in (-0.001, 0.0014)]
    hw("Heat", "IdentificationPlate").loft([loop[::-1] for loop in loops])
    for q in 0.90 * corners + 0.10 * corners.mean(0):
        stud(hw("Brushed"), skin.point(q, -1, 0.0014), -X, 0.0023)


def baggage_frame(wall, seams):
    """Folded edges under the separately measured jamb fasteners."""
    for a, b in [
        ((-1.721, -0.356), (-1.859, -0.355)),
        ((-1.302, -0.362), (-0.678, -0.365)),
        ((-1.740, -0.105), (-1.755, -0.105)),
        ((-1.757, -0.105), (-1.8585, -0.047)),
        ((-1.708, -0.434), (-1.730, -0.434)),
        ((-1.730, -0.437), (-1.728, -0.475)),
    ]:
        lap(seams, wall, -1, a, b)


def fuselage(assembly):
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "cabin_exterior")
    cheek = Mesh()
    for name in ("CabinWhite", "NoseCowlingWhite"):
        m = meshes["Airframe/" + name]
        cheek.add(np.vstack(m.points), np.vstack(m.faces), np.vstack(m.normals))
    wall = Cast(cheek)
    doors = Cast(meshes["Airframe/CabinStripe"])
    belly = Cast(meshes["Airframe/GearStruts"], 2)
    frames = Fasteners(part("Rivet", "Frames"))
    panels = Fasteners(part("Rivet", "Doors"))
    keel = Fasteners(part("Rivet", "Belly"))
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    for side in (-1, 1):
        # Post and three staggered runs along the quarter-light doubler in 0435.
        run(frames, wall, side, (-.604, .097), (-1.210, .057), .029)
        run(frames, wall, side, (-.617, .069), (-1.225, .036), .033)
        run(frames, wall, side, (-.604, .040), (-1.265, .019), .031)
        lap(seams, wall, side, (-.553, .031), (-1.265, .011), .68)
        if side > 0:
            run(frames, wall, side, (-1.78, 0.023), (-1.30, 0.018))
        else:
            baggage_frame(wall, seams)
        # Smooth door leaf in 0435 and 0458. The lower and forward rows
        # are on the fixed surround, except for the moving hinge leaves.
        run(panels, doors, side, (-0.523, -0.352), (-0.523, 0.018), 0.031)
        for x in (0.022, 0.148, 0.417):
            run(keel, belly, -1, (x * side, -1.79), (x * side, 1.044), 0.038)
        lap(seams, belly, -1, (0.014 * side, -1.79), (0.014 * side, 1.044))
        run(keel, belly, -1, (0.29 * side, -1.79), (0.29 * side, 1.044), 0.048)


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


def cap_rows(assembly):
    """Install the fixed fin and moving rudder cap rows in their own finished charts."""
    mounts = {
        "fin": ("Airframe/Fin", "Airframe/TailServices", "cabin_exterior", "FinBolts", "FinCapSeam"),
        "rud": ("ControlSurfaces/Rudder/Surface", "ControlSurfaces/Rudder", "rudder", "CapBolts", "CapSeam"),
    }
    with (Path(__file__).resolve().parents[1] / "design/fin_features.csv").open() as stream:
        entries = list(csv.DictReader(stream))
    for key, (surface, path, role, bolts, seam) in mounts.items():
        host = Cast(assembly.meshes[surface])
        group = assembly.group(path, role)
        for side in (-1, 1):
            row = [
                .001 * np.array([float(r["y_mm"]), float(r["z_mm"])])
                for r in entries if r["host"] == key and int(r["side"]) == side
            ]
            if len(row) != 5:
                raise ValueError(f"Incomplete cap survey for {key} side {side}")
            for uv in row:
                stud(group("Fasteners", bolts), *host.seat(uv, side), .0055)
            # Four in line at the lap. The fifth secures the higher return.
            dz = .006 if key == "fin" else .009
            start, end = row[0] - [0, dz], row[3] - [0, dz]
            direction = (end - start) / abs(end[0] - start[0])
            lap(group("Seam", seam), host, side, start - direction * .012, end + direction * .014)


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
        lap(moving("LapEdge", "CapFold"), rudder, side,
            np.array([-5.472, 1.307]) - RUDDER[1:], np.array([-5.504, 1.387]) - RUDDER[1:])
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

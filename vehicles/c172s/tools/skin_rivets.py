"""Fastener runs and overlapping skins, registered in the local frame of each host."""

import csv
from pathlib import Path

import numpy as np
import wing_data as wd
from wing_data import CONTROLS
from skin_mesh import Cast, Fasteners, grid, pierce, joint, stud
from skin_foils import wing_edges, wing_control, stamps, fin_aft
from surfaces import Y, X, Z, circle, Mesh
from wings import PITOT_PORTS
from airframe_map import fs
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
    profile = ((0, -.00012), (.00012, .00062), (.00078, .00070), (.00194, .00017))
    if host.axis == 2 and side > 0 and scale == .65:
        # A shallow rolled band across the crown catches the sky.
        profile = ((0, -.00014), (.00024, .00038), (.00218, .00065), (.00330, -.00008))
    rows = [[host.point(uv+scale*d*across,side,scale*h) for uv in offsets]
            for d,h in profile]
    grid(mesh, rows, side < 0)


def dorsal_flange(assembly, crown):
    """Turn the rounded nose of the dorsal down onto the cone (0447)."""
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    metal = hw("Enamel", "DorsalFoot")
    t = np.linspace(np.pi, 0., 17)
    run = np.array([[.021, -y] for y in (2.017, 2.055, 2.093, 2.131, 2.169, 2.207)])
    plan = np.vstack((run[::-1]*[-1,1], np.c_[.021*np.cos(t), -1.996+.023*np.sin(t)], run))
    # The short flange dies into the rising fillet.
    w = np.clip((2.207+plan[:,1])/.155, .46, 1.)
    rows = [[crown.point((x*k, y-(1-k)*max(0.,y+1.996)),1,d*f) for (x,y),f in zip(plan,w,strict=True)]
            for k,d in ((1.,-.0003),(1.,.00145),(.90,.0023),(.08,.0024))]
    grid(metal,rows,True)
    top = np.array(rows[-1])
    mid = len(top)//2
    grid(metal, [top[:mid], top[:mid:-1]], True)
    metal.add(top[mid-1:mid+2], np.array([[2,1,0]]))
    hw("Seam", "DorsalSeam").sweep(rows[1], .00053, Z, 6)
    for xy in ((-.013,-1.99),(.013,-1.99),(-.018,-2.079),(.018,-2.079)):
        p,n = crown.seat(xy,1)
        stud(hw("Fasteners","DorsalBolts"),p+.0021*Z,n,.004)


def tail_ports(assembly):
    """Locate fixed fuselage laps, inspection lids and the ID plate on the final sheet."""
    from skin_fittings import FIXTURES

    base = assembly.meshes["Airframe/TailCone"]
    hw = assembly.group("Airframe/TailServices", "cabin_exterior")
    skin = Cast(base)
    dorsal_flange(assembly, Cast(base, 2))
    marks = {}
    with (Path(__file__).resolve().parents[1] / "design/cone_features.csv").open() as stream:
        for row in csv.DictReader(stream):
            marks[row["id"]] = (int(row["side"]), .001 * np.array([
                float(row["y_mm"]), float(row["z_mm"])]))
    rivets = Fasteners(assembly.group("Airframe/Rivets", "cabin_exterior")("Rivet", "Cone"))
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    # 0446 and 0467 meet at the turned lap of the port quarter.
    # Carry both drill lines through their respective joints, then
    # ease them back to the surveyed aft runs before the fairing.
    for key, (_, uv) in marks.items():
        if key.startswith(("portUpper.", "portLower.")):
            upper = key.startswith("portUpper.")
            t = np.clip((-uv[0] - 1.866) / 1.17, 0., 1.)
            rise = .065218 if upper else .055488
            uv[1] += rise * (1-t)**2 * (1+2*t)
    for side, uv in marks.values():
        rivets.head(*skin.seat(uv, side))
    for run_name in ("portUpper", "starUpper", "portLower", "starLower"):
        row = sorted((q[0], q[1] - .009, side) for key, (side, q) in marks.items()
                     if key.startswith(run_name + "."))
        if run_name == "portUpper":
            # Port lap below the last rivet row, independently seated
            # on the cone. Feather the offset into the forward joint.
            row = [(y,z-.0055*np.clip((-y-3.37)/.58,0,1),hand) for y,z,hand in row]
        if run_name == "portLower":
            # 0469. The last head is on the transverse return, below
            # this joint. Continue through the preceding row to the bend.
            y, z, hand = row[1]
            row[0] = (-4.159, z + .002, hand)
        if run_name == "starLower":
            # In 0453 the lap runs under the stabilizer past its last head.
            first, second = np.array(row[:2])
            row.insert(0, tuple(first + (first-second)*.024/(second[0]-first[0])))
        for i in range(0, len(row) - 1, 6):
            start, stop = row[i], row[min(i + 6, len(row) - 1)]
            pitch = .005 if run_name == "portUpper" and start[0] < -3.68 else .048
            lap(seams, skin, start[2], start[:2], stop[:2], step=pitch)
    # The square and oblique views give different cover stations on the two sides.
    radial = np.stack(circle(40), 1)
    for side, name in ((-1, "port_inspection"), (1, "starboard_inspection")):
        port = FIXTURES[name]
        center = .001 * np.array(port["center_yz_mm"])
        screws = .001 * np.array(port["bolts_yz_mm"])
        radius = .0005 * np.array(port["diameter_yz_mm"])
        angle = np.deg2rad(port["angle_deg"])
        c, s = np.cos(angle), np.sin(angle)
        axes = np.array([[c, s], [-s, c]])
        outer, inner = [
            np.array([skin.point(center + d, side) for d in radial * (radius - gap) @ axes])
            for gap in (0., .0007)
        ]
        pierce(base, center, .085, 0, side, outer, window=lambda q: q[:, :, 0].mean(1) * side > 0)
        joint(hw("Seam"), outer, inner, side * X)
        hw("Enamel").cap(inner[::side])
        # Bolt triangle is clocked, with its forward screw above the centreline.
        for q in screws:
            p, n = skin.seat(q, side)
            stud(hw("Fasteners"), p, n, 0.005)
    # Anodised plate under the port inspection cover in 0469.
    corners = .001 * np.array(FIXTURES["identification"]["corners_yz_mm"])
    loops = [np.array([skin.point(q, -1, h) for q in corners]) for h in (-0.001, 0.0014)]
    hw("Heat", "IdentificationPlate").loft([loop[::-1] for loop in loops])
    # Anonymous field lines. No serial, type, or maker information.
    from skin_mesh import grid
    light = hw("OldZinc","PlateFields")
    origin = .5*(corners.max(0)+corners.min(0))
    for z in (-.013,-.004,.005,.014):
        for a,b in ((-.046,-.019),(-.016,.018),(.021,.046)):
            p = skin.point(origin+[a,z], -1, .00185)
            q = skin.point(origin+[b,z], -1, .00185)
            grid(light, [[p,q],[p+.00065*Z,q+.00065*Z]],True)
    # Generic bay index A2 in the upper left field.
    for poly in [[(0,0),(2,5),(4,0)],[(1,2),(3,2)],
                 [(5,4),(6,5),(8,5),(9,4),(5,0),(9,0)]]:
        for start, end in zip(poly, poly[1:]):
            d = np.subtract(end,start)
            offset = .00033*np.array([-d[1],d[0]])/np.linalg.norm(d)
            grid(light, [[skin.point(origin+[-.04,.006]+.001*np.array(k)+sg*offset,-1,.00192)
                          for k in (start,end)] for sg in (-1,1)],True)
    for q in 0.90 * corners + 0.10 * corners.mean(0):
        stud(hw("Brushed"), skin.point(q, -1, 0.0014), -X, 0.0023)


def fuselage(assembly):
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "cabin_exterior")
    belly = Cast(meshes["Airframe/GearStruts"], 2)
    keel = Fasteners(part("Rivet", "Belly"))
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    for side in (-1, 1):
        # The aft runs belong to the formed pan. Keep the forward holes
        # in the tooling frame so they stay registered with the strut foot.
        for x, intervals in ((.022,75),(.148,75),(.290,59),(.417,75)):
            for y in np.linspace(-1.79,1.044,intervals+1):
                if y >= -.62 and ((x-STRUT_X)/.083)**2+((y-STRUT_Y)/.133)**2 >= 1:
                    keel.head(*belly.seat((side*x,y),-1))
        lap(seams, belly, -1, (0.014 * side, -1.79), (0.014 * side, 1.044))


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
            reach = (.094 if side < 0 else .101) if key == "rud" else .014
            lap(group("Seam", seam), host, side, start - direction * .012,
                end + direction * reach, step=.0065)


def cap_hardware(assembly, fin):
    """Upper seam, mounts and the two rows of dimpled fasteners in 0448/0452."""
    from skin_foils import RUDDER
    group = assembly.group("Airframe/TailServices", "cabin_exterior")
    moving = assembly.group("ControlSurfaces/Rudder", "rudder")
    rudder = Cast(assembly.meshes["ControlSurfaces/Rudder/Surface"])
    for side in (-1, 1):
        # Narrow rolled splice at the aft end of the fixed spar fairing.
        flange = group("LapEdge", "SparFlange")
        lap(flange, fin, side, (-5.429, 1.301), (-5.464, 1.382), 1.3)
        lap(moving("LapEdge", "CapFold"), rudder, side,
            np.array([-5.499, 1.307]) - RUDDER[1:], np.array([-5.533, 1.387]) - RUDDER[1:])
        for yz in [(-4.321, 0.320), (-4.365, 0.349), (-4.399, 0.382), (-4.438, 0.414)]:
            stud(group("Fasteners", "FilletBolts"), *fin.seat(yz, side), 0.0048)
        seam = group("Seam", "DorsalSeam")
        # Both diagonals are seated after the dorsal is formed.
        # Low flange over the tail cone and the last screw at its aft end.
        for start, end in [((-4.305, .050), (-4.565, .013)),
                           ((-4.565, .013), (-4.869, -.034))]:
            lap(seam, fin, side, start, end, 1.25)
        for yz in [(-4.565, .018), (-4.851, -.026)]:
            stud(group("Fasteners", "FilletBolts"), *fin.seat(yz, side), .0046)
        heads = Fasteners(moving("Rivet", "Pressings"))
        for z in np.linspace(-.396, -.18, 8):
            heads.head(*rudder.seat((fin_aft(z) - .079, z) - RUDDER[1:], side))
        for z in np.linspace(-0.16, 1.19, 39):
            heads.head(*rudder.seat((min(fin_aft(z) - .066,-5.030-.504*z if z < 0 else -5.005-.504*z), z) - RUDDER[1:], side))


def flight(assembly, base):
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "wing_hardware")
    fin = Cast(meshes["Airframe/Fin"])
    cap_hardware(assembly, fin)
    stab = Cast(meshes["Airframe/Stabilizer"], 2)
    for s, hand in ((-1, "Left"), (1, "Right")):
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
        # Keep the 0473 intersection near the root. 0449 resolves
        # the port end farther aft, beyond the 0473 field.
        def runout(x):
            t = np.clip((x-.824)/.593,0,1) if s < 0 else 0
            return -.077*t*t*(3-2*t)
        # Keep the seam on the compound turn inboard of the first
        # hanger. Long chords there fall through the leading radius.
        samples = np.r_[np.linspace(.185,.525,92,endpoint=False),np.linspace(.525,1.533,84)]
        line = [stab.point((s*x, -4.266 - .120*x + runout(x)), 1, .00049)
                for x in samples]
        parting = assembly.group("Airframe/TailServices", "cabin_exterior")
        parting("LapEdge", "StabilizerLap").sweep(line, .00042, Y, 8)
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
            buttons = Fasteners(assembly.group(path, part_role)("Enamel", "Pressings"))
            host = Cast(meshes[path + "/Surface"], 2)
            if name == "Flap":
                from wing_survey import jig
                for station in wd.HINGES["Flap"]:
                    for dx, y in wd.fixtures["flap_track"]["head_xy_mm"]:
                        x = station-wd.HINGES["Flap"][0]+dx*.001
                        uv = jig([s*x,y*.001,0])[:2]-origin[:2]
                        buttons.head(*host.seat(uv,-1))
            for x in stamps(a, b, count):
                uv = [x * s, wing_edges(x)[1] + 0.03] - origin[:2]
                for sign in (-1, 1):
                    (buttons.flush if sign>0 else buttons.head)(*host.seat(uv, sign))
            for x in np.linspace(a + 0.017, b - 0.017, round((b - a) / 0.035)):
                for sign in (-1, 1):
                    front = wing_control(x, name == "Flap")[0]
                    # The fastener row follows the rolled edge.
                    aft_row = .0083
                    for d in (aft_row, 0.91 * (front - wing_edges(x)[1])):
                        if d > .02 and any(abs(x-u)<.034 for u in (*wd.HINGES[name],wd.sockets.rod_mm[0][0]*.001,wd.flap.push_ws*wd.INCH)):
                            continue
                        place = buttons.flush if sign>0 and d>.02 else buttons.head
                        place(*host.seat([x * s, wing_edges(x)[1] + d] - origin[:2], sign))


def build(assembly, base):
    fuselage(assembly)
    flight(assembly, base)


def factory_rows(assembly):
    """Seat bulkhead rows on the final skins, independent of adjacent sheet laps."""
    meshes = assembly.meshes
    part = assembly.group("Airframe/Rivets", "cabin_exterior")
    rows = Fasteners(part("Rivet", "Bulkheads"))
    wall = Cast(meshes["Airframe/CabinWhite"])
    belly = Cast(meshes["Airframe/GearStruts"], 2)
    shell = Fasteners(part("Rivet", "Belly"))
    for y in np.linspace(-1.762,-.665,30):
        outer = np.interp(-y,[.62,.86,1.2,1.67,1.78],[.429,.384,.345,.316,.313])
        for x in (.0235,.158,outer):
            for side in (-1,1):
                shell.head(*belly.seat((side*x,y),-1))
    for y in np.linspace(-1.763,-.652,24):
        x = np.interp(-y,[.65,.96,1.45,1.78],[.303,.275,.245,.244])
        for side in (-1,1):
            shell.head(*belly.seat((side*x,y),-1))
    cone = Cast(meshes["Airframe/TailCone"])
    fin = Cast(meshes["Airframe/Fin"])
    for s in (-1, 1):
        # FS 205.812 is the frame. The standing flange covers the frame
        # and breaks aft of it. The next row forward is visible in 0473.
        run(rows, fin, s, (-3.827, .534), (-3.827, .751), .037)
        run(rows, fin, s, (-4.142, .530), (-4.142, .748), .036)
        for station in (8.125, 27.03, 44., 56.70, 65.33, 80., 90., 108.):
            y = fs(station)
            for x in np.arange(1,11) * (.035 if station == 108 else .038):
                rows.head(*belly.seat((s*x, y), -1))
        # Port rows are in supplemental_features.csv. The fixed baggage
        # table supplies the middle row behind the post.
        if s > 0:
            frames = Fasteners(part("Rivet", "Frames"))
            run(frames, wall, s, (-.604, .226), (-1.202, .253), .029)
            run(frames, wall, s, (-.618, .202), (-1.177, .232), .031)
        # Both runs stay on the moving doubler below and behind the glass.
        door = "Airframe/Doors/" + ("Left" if s < 0 else "Right")
        leaf = Cast(meshes[door + "/CabinStripe"])
        jamb = Fasteners(assembly.group(door, "cabin_exterior")("Rivet", "Rivets/Doors"))
        run(jamb, leaf, s, (-.536, -.296), (-.536, .039), .028)
        run(jamb, leaf, s, (-.564, .057), (-.564, .540), .030)
        for station, low, high in ((90, -.28, .14), (108, -.285, .116)):
            if s > 0:  # Port runs follow the measured baggage jambs.
                run(rows, wall, s, (fs(station), low), (fs(station), high))
        # The dorsal and conical panels meet at their shared edge.
        # 0447/48 and 0473 show no parallel constant-height seam.
        for station, low, high in ((124, -.211, .077), (142, -.193, .438),
                                   (178, -.066, .427), (205.812, .100, .248),
                                   (228.687, .447, .475)):
            run(rows, cone, s, (fs(station), low), (fs(station), high))
    hardware = assembly.group("Airframe/TailServices", "cabin_exterior")
    p, n = cone.seat((fs(117.25), .164), -1)
    hardware("Brushed", "StaticRim").revolve(p,n,[
        (-.001,.0118),(.0008,.0118),(.0014,.0109),
        (.00165,.003),(.0013,.002),(-.001,.002)],24,True)
    hardware("Oxide", "StaticPort").bar(p, p+.0014*n, .002, 12)


def surveyed_tail(assembly):
    """Replace surveyed seats in the finished charts, before compaction.

    Indices refer to the original per-mesh drawing order. Negative indices
    identify new heads. The compactor drops vertices of cancelled heads.
    """
    # 0448–51, 0473 and 0475 show a dark drive just above each
    # elevator sleeve. Its turned mounting ear lands on the fixed
    # bearing, clear of the moving torque tube and collar.
    ear = assembly.group("Airframe/TailServices", "cabin_exterior")("Enamel", "BearingEar")
    for side in (-1, 1):
        reach = .072 if side < 0 else .077
        ear.box(np.array([side*(reach+.0655)/2, -4.749, .403]),
                (.032, reach-.0655, .022), .010, 5, axes=(Y,-X,Z), bevel=.0012)
    surfaces = {}
    touched = set()
    table = Path(__file__).resolve().parents[1] / "design/tail_seats.csv"
    with table.open() as stream:
        rows = list(csv.DictReader(stream))
    for row in rows:
        path, host = row["mesh"], row["surface"]
        mesh = assembly.meshes[path]
        i = int(row["index"])
        leaf = path.split("/")[-1]
        radius = {"HingeScrews": .004, "HornBolts": .0051, "ShoeBolts": .005,
                  "SaddleScrews": .004, "SaddleScrewsDark": .0054,
                  "FilletBolts": .0048, "HornButtons": .0028, "BalanceBolts": .0031}.get(leaf)
        stride = 25 if radius is None else (52 if radius < .004 else 146)
        start = stride * i
        # The saddle combines five cross drives and five small buttons per side.
        valid = (0 <= i < 5 and mesh.count == 1980 if leaf == "SaddleScrews"
                 else start < mesh.count and mesh.count % stride == 0)
        if (path, i) in touched or not valid:
            raise ValueError(f"Unexpected tail drawing index {path} {i}")
        touched.add((path, i))
        if host == "delete":
            tri = np.vstack(mesh.faces)
            remove = (tri >= start) & (tri < start + stride)
            if not np.array_equal(remove.any(1), remove.all(1)) or not remove.any():
                raise ValueError(f"Bad fastener topology at {path} {i}")
            mesh.faces = [tri[~remove.any(1)]]
            continue
        if host not in surfaces:
            axis = 2 if "Stabilizer" in host or "Elevator" in host else 0
            surfaces[host] = Cast(assembly.meshes[host], axis)
        ab = .001 * np.array([float(row["a_mm"]), float(row["b_mm"])])
        p, n = surfaces[host].seat(ab, int(row["side"]))
        target = mesh if i < 0 else Mesh()
        if radius:
            stud(target, p, n, radius)
        else:
            Fasteners(target).head(p, n)
        if i >= 0:
            if target.count != stride:
                raise ValueError(f"Unexpected fastener size on {path}")
            for attr in ("points", "normals"):
                blocks = getattr(mesh, attr)
                if len(blocks) > 1:
                    blocks[:] = [np.vstack(blocks)]
                blocks[0][start:start + stride] = np.vstack(getattr(target, attr))

    surveyed_laps(assembly, table.with_name("tail_seams.csv"))
    survey_wicks(assembly, table.with_name("wick_seats.csv"))
    survey_lamp(assembly.meshes, table.with_name("lamp_seat.csv"))
    survey_horn_seams(assembly, table.with_name("horn_seams.csv"))


def surveyed_laps(assembly, table):
    """Diagonal fin splice and paired frame lap at the rounded port corner."""
    meshes = assembly.meshes
    with table.open() as stream:
        rows = list(csv.DictReader(stream))
    fin = Cast(meshes["Airframe/Fin"])
    seam = meshes["Airframe/TailServices/DorsalSeam"]
    # Edge traced around the 0473 bolt group and returned into the nose.
    path = .001*np.array([[-4151,759],[-4153,764],[-4186,793],
                          [-4302,908],[-4309,919],[-4304,934],[-4281,958]])
    for hand in (-1,1):
        joint = assembly.group("Airframe/TailServices","cabin_exterior")
        foot = .498
        for y in (-4.153,-4.149):
            lap(joint("LapEdge","DorsalJoint"),fin,hand,(y,foot),(y,.781),.66,.012)
        # 0473 shows the line of domes just below the dorsal lap.
        # Return the lap to the nose along the top of the row.
        start,end = np.array([-4.151,.781]),np.array([-3.933,.785])
        lap(seam,fin,hand,start,end,.76,.009)
        # At the front the edge curls into the crest. The lower line
        # seen at this angle is the rivet row on the same panel.
        lap(seam,fin,hand,end,(-3.907,.792),.76,.004)
        heads = Fasteners(assembly.meshes["Airframe/Rivets/Tail"])
        for t in np.linspace(.07,.93,8):
            heads.head(*fin.seat(start+t*(end-start)-[0,.012],hand))
        for a,b in zip(path,path[1:]):
            lap(seam, fin, hand, a, b, .76, .016)
    diagonal_laps(assembly, fin, seam, rows)
    host = Cast(meshes["Airframe/TailCone"])
    points = [.001*np.array([float(r["y_mm"]), float(r["z_mm"])])
              for r in rows if r["surface"] == "Airframe/TailCone"]
    for a,b in zip(points,points[1:]):
        lap(meshes["Airframe/LapJoints"], host, -1, a, b, .65, .022)


def diagonal_laps(assembly, fin, seam, rows):
    """Carry the spar lap and its rivets through the title band (0448, 0452, 0473)."""
    from surfaces import Mesh
    mesh = assembly.meshes["Airframe/Rivets/Tail"]
    p = np.vstack(mesh.points).reshape(-1,25,3)
    n = np.vstack(mesh.normals).reshape(-1,25,3)
    for side in (-1,1):
        route = .001*np.array([[float(r["y_mm"]),float(r["z_mm"])] for r in rows
                              if r["surface"]=="Airframe/Fin" and int(r["side"])==side])
        foot = .498
        # A single sheared edge from the cap to the short upright
        # turn. Keep the knuckle tangent to both cuts.
        route = np.vstack(([-4.195,foot],[-4.195,.511],[-4.196,.516],
                           [-4.199,.521], route[-1]))
        run = np.vstack((route[:-1],np.linspace(*route[-2:],161)[1:]))
        across = np.gradient(run,axis=0)[:,::-1]*[-1,1]
        across /= np.linalg.norm(across,axis=1)[:,None]
        grid(seam,[[fin.point(q+d*v,side,h) for q,v in zip(run,across)]
                   for d,h in ((0,-.00012),(.00014,.00053),(.0006,.00055),(.00131,.00018))],
             side < 0)
        # The two sets of 32 buttons were punched before the final section
        # width was applied. Identify them by the original forming line.
        x,y,h = p.mean(axis=1).T
        start, = np.flatnonzero((x*side>0) & (abs(h-.664)<.006) & (abs(y+4.240)<.006))
        ix = start + np.arange(32)
        if np.any(np.diff(h[ix])<.025) or np.any(abs(y[ix]+4.24+.765*(h[ix]-.664))>.024):
            raise ValueError("fin spar row missing")
        new = Mesh()
        head = Fasteners(new)
        for height in np.linspace(.522,1.673,len(ix)):
            y0 = np.interp(height,route[:,1],route[:,0])
            head.head(*fin.seat((y0+.009,height),side))
        p[ix] = np.vstack(new.points).reshape(-1,25,3)
        n[ix] = np.vstack(new.normals).reshape(-1,25,3)
    mesh.points = [p.reshape(-1,3)]
    mesh.normals = [n.reshape(-1,3)]


def survey_wicks(assembly, table):
    """Seat the shoe on the finished skin and set the slight droop after the ferrule."""
    from surfaces import unit

    with table.open() as stream:
        rows = list(csv.DictReader(stream))
    for row in rows:
        parent, name = row["path"].rsplit("/", 1)
        key = parent + "/" + row["host"]
        group = assembly.group(parent, "elevator", assembly.metadata[key][2])
        host = Cast(assembly.meshes[key], 2)
        x, y, toe, length, dz = (.001*float(row[k+"_mm"]) for k in
                                 ("x", "y", "toe", "length", "rise"))
        size = .041 if row["host"] == "BalanceHorn" else .050
        # The narrow plate lies on a tangent between the two screw centres.
        a, b = [host.point((x-t*toe, y+t*size), 1) for t in (.15, .85)]
        forward = unit(b-a)
        normal = unit(np.cross(X, forward))
        cross = unit(np.cross(forward, normal))
        pad = .5*(a+b) - .5*size*forward + .00075*normal
        group("Brushed", name+"Base").box(
            pad+(.5*size-.002)*forward, (.010, .0017, size+.003), .0048, 3, (cross, normal, -forward))
        for run in (.009, size-.009):
            pos = pad + run*forward
            group("Fasteners", name+"Rivets").bar(pos-.001*normal, pos+.0017*normal, .002, 8)
        start = pad + .001*normal
        tip = start + np.array([toe * length / size, -length, dz])
        joint = tip + .013*unit(start-tip)
        shaft = np.linspace(start, joint, 4)
        shaft[1] += .0035*normal
        shaft[2] += .002*normal
        group("HardRubber", name).sweep(shaft, [.002, .00145, .0011, .00095], X, 8)
        group("Chrome", name+"Tip").bar(joint, tip, .001, 8, tip=.0007)


def survey_lamp(meshes, table):
    """Carry the whole optical stack, keeping the shroud foot on the rudder."""
    with table.open() as stream:
        row, = csv.DictReader(stream)
    delta = .001 * np.array([0, float(row["dy_mm"]), float(row["dz_mm"])])
    path = "ControlSurfaces/Rudder/"
    for suffix in ("Light", "LightRim", "LightSeal", "LightReflector", "LightShroud",
                   "LightBoot", "Socket", "Bulb", "Ferrule", "Flutes"):
        part = meshes[path + ("LensFlutes" if suffix == "Flutes" else "Tail"+suffix)]
        points = np.vstack(part.points)
        weight = 1
        if suffix == "LightShroud":
            rings = points[:160, 1].reshape(5, 32).mean(1)
            weight = np.clip((points[:, 1:2] - rings[1]) / (rings[2] - rings[1]), 0, 1)
        part.points = [points + weight * delta]


def survey_horn_seams(assembly, table):
    """Trace the tip joints independently to the edges of each moving sheet."""
    path = "ControlSurfaces/Elevator"
    edge = assembly.group(path, "elevator")("LapEdge", "CapSeam")
    charts = {key: Cast(assembly.meshes[path + "/" + key], 2)
              for key in ("BalanceHorn", "Surface")}
    runs = {}
    with table.open() as stream:
        for row in csv.DictReader(stream):
            host = charts[row["host"]]
            a, b = [.001 * np.array([float(row[t + i + "_mm"]) for t in "xy"])
                    for i in "12"]
            points = runs.setdefault(row["run"], [])
            # Stay seated across the narrow raised pressings at the port fold.
            spacing = .002 if row["run"] == "port fold" else .010
            count = max(2, round(np.linalg.norm(b - a) / spacing) + 1)
            samples = np.linspace(a, b, count)
            if points:
                samples = samples[1:]
            points.extend(host.point(uv, 1, .00025) for uv in samples)
    for kind, points in runs.items():
        edge.sweep(points, .00088 if kind == "port return" else .00068, Z, 6)
    # Two drill runs follow the root bevel in 0451. Seat the heads
    # after transport, so that they follow the finished die and gap.
    upper = charts["Surface"]
    heads = Fasteners(assembly.meshes[path + "/Pressings"])
    for x, y in ((208,43),(220,105),(235,170),(247,235),(260,297),
                 (469,44),(462,105),(470,159),(483,220)):
        heads.head(*upper.seat((.001*x,-.001*y),1),.00265)
    # Fold alongside the starboard press, running out at the tab.
    lap(edge, upper, 1, (.589,-.024), (.591,-.299), .39, .004)

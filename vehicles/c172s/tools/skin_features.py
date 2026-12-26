"""Measured exterior hardware shared by the two station-frame airframes.

The survey uses millimetres in the side (Y,Z) or top (X,Y) chart. Resolve
the third coordinate and the seat normal only after the final cuts and fairing.
"""

import csv
from pathlib import Path

import numpy as np

from exterior import grab_handle
from skin_fittings import door_latch, refuelling_plate
from skin_baggage import luggage_latch
import skin_doors
from skin_mesh import Cast, Fasteners, stud
from skin_nose import bowl_seat
from skin_rivets import lap
from surfaces import Mesh, X, Y, Z, rounded, unit


def survey():
    """Read the fixed sheet locations, preserving feature IDs in fabrication order."""
    with (Path(__file__).resolve().parents[1] / "design/front_features.csv").open() as stream:
        marks = {}
        for row in csv.DictReader(stream):
            key = row["id"]
            if key in marks or key[0] not in ("P", "S"):
                raise ValueError(f"Invalid survey ID {key}")
            xy = row["sheet"] == "fixed_deck" or row["sheet"] == "deck"
            chart = "dy_dz" if row["sheet"] == "hinge" else "xy" if xy else "yz"
            if row["chart"] != chart:
                raise ValueError(f"Wrong chart for {key}")
            uv = .001 * np.array([float(row["a_mm"]), float(row["b_mm"])])
            # Final chart coordinates include the fixed jamb lands and hatch shift.
            marks[key] = (uv, row["kind"], .001 * float(row["radius_mm"] or 0), xy)
    return marks


def cheek(meshes):
    """A single outer envelope at the joins between the cowl, cabin and belly."""
    body = Mesh()
    for name in ("CabinWhite", "NoseCowlingWhite", "NoseCowlingStripe",
                 "GearStruts", "CowlHardware/ServiceDoor", "TailCone", "CabinTrim"):
        m = meshes["Airframe/" + name]
        body.add(np.vstack(m.points), np.vstack(m.faces), np.vstack(m.normals))
    return Cast(body)


def splices(seams, wall, side, marks):
    """Follow the lower stringer from the jamb and turn up at the doubler."""
    for a, b in (("lap.10", "lap.0"), ("lap.0", "lapF.0"), ("lapF.0", "lap0.0")):
        lap(seams, wall, side, marks[a] - [0, .007], marks[b] - [0, .007])
    lap(seams, wall, side, marks["post.4"] - [.014, 0], marks["post.0"] - [.014, 0])
    if side > 0:
        rim = [marks[f"outline.{i}"] for i in range(16)]
        for a, b in zip(rim, np.roll(rim, -1, axis=0)):
            lap(seams, wall, side, a, b, scale=.79)


def oil_button(cowl, deck, uv, radius):
    """A flush ring and centre on the fixed deck, outside the oil door rebate."""
    p, n = deck.seat(uv, 1)
    cowl("Heat", "OilRings").revolve(p, n, [
        (-.001, radius), (.00025, radius), (.00038, .0024),
        (.00038, .0021), (-.001, .0021)], 16, True)
    cowl("Brushed", "OilButtons").bar(p - .0007 * n, p + .0003 * n, .0022, 16)


def hinge_leaf(part, door, side, pin, marks, name):
    """Place a stamped leaf relative to its hinge pin, including the tapered end."""
    n = side * X
    base = door.point(pin[1:] - [.090, 0], side, .0072)
    origin = np.array([base[0], pin[1], pin[2]])
    seats = [uv for key, uv in marks.items() if key.startswith(name + ".")]
    length = -min(y for y, _ in seats) + .010
    lower = name == "hingeLower"
    # The port leaf centreline is offset from the pin in the oblique
    # exposure. Keep the bearing fixed and align the stamped web with it.
    inset = (.013 if lower else -.006) if side < 0 else 0.
    origin += inset * Z - .002 * Y
    drop = (-.006 if lower else -.008) if side < 0 else -.005 if lower else 0.
    spans = ((0., .024), (.5, .024), (.76, .021), (.93, .014), (1., .006)) if lower else (
        (0., .021), (.6, .020), (.82, .017), (.94, .011), (1., .005)
    )
    # Clear the fixed A post at the pin, then taper into the pressed
    # skin. The painted stiffener and its rivets share the same plane.
    along = -length*Y - .0035*n
    sections = []
    for t, radius in spans:
        ring = rounded(.005, 2 * radius, .0021, 3)
        center = origin - .0025 * n + t * along + drop * t * Z
        sections.append(center + np.outer(ring[:, 0], X) + np.outer(ring[:, 1], Z))
    part("WhitePaint").loft(sections)
    end = origin + along + drop * Z
    part("Enamel").bar(origin + .001 * n - .012 * Y, end + .001 * n + .024 * Y,
                       .006, 12, .002)
    for y, z in seats:
        head = origin - y / length * along + (z - inset) * Z
        part("Enamel", "HingeHeads").revolve(head, n, [
            (-.001, .00315), (.0002, .00315), (.00047, .0027),
            (.00047, .00228), (.00008, .00202)], 12)


def static_placard(hw, wall, center):
    """Small service label above the port static tap in 0435, 0436 and 0462."""
    def lift(q, depth):
        return wall.point(center + q * [-.001, .001], -1, depth)

    rim = rounded(29., 16., 3., 3)
    hw("Enamel", "StaticPlacard").cap(np.array([lift(q, .0005) for q in rim]))
    ink = hw("Oxide", "StaticLegend")
    # Local millimetres. Both the stock and the ink follow the curved cheek.
    strokes = {
        "S": [[(1, 1.45), (-1, 1.45), (-1, 0), (1, 0), (1, -1.45), (-1, -1.45)]],
        "T": [[(-1, 1.45), (1, 1.45)], [(0, 1.45), (0, -1.45)]],
        "A": [[(-1, -1.45), (0, 1.45), (1, -1.45)], [(-.65, -.45), (.65, -.45)]],
        "I": [[(0, 1.45), (0, -1.45)]],
        "C": [[(1, 1.45), (-1, 1.45), (-1, -1.45), (1, -1.45)]],
    }
    for letter, x in zip("STATIC", (-7.1, -4.1, -1.1, 1.9, 4.2, 6.5), strict=True):
        for line in strokes[letter]:
            path = np.asarray(line) + [x, 0]
            for a, b in zip(path, path[1:]):
                d = b - a
                v = .225 * d[::-1] * [-1, 1] / np.linalg.norm(d)
                ink.cap(np.array([lift(q, .00068) for q in (a - v, b - v, b + v, a + v)]))


def baggage(assembly, wall, frames):
    """Keep the surround fixed and the release and four lock screws on the leaf."""
    path = "Airframe/Doors/Baggage"
    door = Cast(assembly.meshes[path + "/CabinStripe"])
    heads = Fasteners(frames("Rivet", "BaggageHeads"))
    fixed = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    marks = {}
    with (Path(__file__).resolve().parents[1] / "design/baggage_features.csv").open() as stream:
        for row in csv.DictReader(stream):
            key = row["id"]
            uv = .001 * np.array([float(row["y_mm"]), float(row["z_mm"])])
            if row["host"] == "bag":
                marks[key] = uv
            elif key in ("bagBolt", "bagTop"):
                stud(fixed("Fasteners", "BaggageStuds"), *wall.seat(uv, -1),
                     .005 if key == 'bagTop' else .004, recessed=True)
            else:
                heads.head(*wall.seat(uv, -1), .00255)
    luggage_latch(assembly.group(path, "cabin_exterior"), fixed, door, marks)


def supplemental_rows(frames, wall):
    """Resolve the lower cowl and quarter rows separately from the fixed jamb survey."""
    heads = Fasteners(frames("Rivet", "CheekAndQuarter"))
    path = Path(__file__).resolve().parents[1] / "design/supplemental_features.csv"
    with path.open() as stream:
        for row in csv.DictReader(stream):
            side = -1 if row["id"].startswith("P.") else 1
            uv = .001 * np.array([float(row["y_mm"]), float(row["z_mm"])])
            heads.head(*wall.seat(uv, side), .001 * float(row["radius_mm"]))


def pitot_flange(assembly):
    """Resolve 0432–0434 drive locations on the finished lower wing."""
    wing = Cast(assembly.meshes["Airframe/HighWingTrim"], 2)
    group = assembly.group("Airframe/WingHardware", "cabin_exterior")
    import wing_rows
    for r in wing_rows.records(-1,-1,('fastener',)):
        stud(group("Fasteners", "PitotBolts"), *wing.seat(wing_rows.xy(r,-1), -1), .0055)


def bowl_split(points):
    """Fit the split section through the two front screws and the lip drive.

    0436 and 0437 meet at half breadth 435 mm on the joint and 433 mm
    at the upper screw. The return turns in to 415 mm at the lip drive.
    """
    x, y, z = points.T
    def ramp(a):
        u = np.clip(a, 0, 1)
        return u*u*(3-2*u)

    weight = ramp((abs(x)-.365)/.042) * ramp((y-1.72)/.16)
    weight *= np.exp(-((z-.032)/.101)**2)
    reach = ramp((1.966-y)/.080)
    scale = ramp((1.926-y)/.031)
    return np.column_stack((x + np.sign(x)*.0205*weight*reach,
                            y - np.where(x < 0, .0056, .0096)*weight*scale,
                            z - .0043*weight*scale))


def oil_crown(points):
    """Fair the oil hinge into the deck at its 0457 and 0459 corners."""
    x, y, z = points.T
    # A flat run under the knuckles keeps their common pin straight.
    normal = x - .267 + .301*(y-1.146)
    outside = np.maximum(abs(normal)-.012, 0)/.068
    beyond = np.maximum(abs(y-1.212)-.077, 0)/.072
    w = np.clip(1 - outside**2 - beyond**2, 0, 1)**2 * (z > .2)
    return points + np.outer(w, [.008, .0017, .0053])


def bonnet(meshes):
    """Loft the exterior-only crown from the upper firewall to the bowl roll.

    Use actual loft stations to carry both faces of the removable panels.
    The x² term sets the crossfall, fading with zero slope at the cheeks.
    No projection from a cabin eye enters these coefficients.
    """
    points = np.vstack([p for name in ("NoseCowlingWhite", "NoseBowl/WhitePaint")
                        for p in meshes["Airframe/"+name].points])
    x, y, z = points.T
    centre = points[(abs(x)<1e-5) & (z>.2) & (y>.97)]
    rows = np.unique(centre[:,1])
    datum = [centre[centre[:,1]==r,2].max() for r in rows]

    def smooth(t):
        t = np.clip(t,0,1)
        return t*t*(3-2*t)

    def lift(x,y):
        t = np.clip((y-1.021555)/.96265, -.06, 1)
        crown = .40726 - .112*t - .05227*t**2 - .01625*t**4 - .0055*t**9
        u = x/(.440-.135*smooth((y-1.55)/.31))
        rise = crown-np.interp(y,rows,datum)+u*u*(.012-.00386*(2*t-1))
        return np.maximum(1-u*u,0)**2 * rise

    # Keep the full straight hinge line on a single tangent plane.
    a,b = .255,1.214
    h = lift(a,b)
    dx = (lift(a+.001,b)-lift(a-.001,b))*500
    dy = (lift(a,b+.001)-lift(a,b-.001))*500

    def form(p):
        x,y,z = p.T
        plane = h + dx*(x-a) + dy*(y-b)
        w = smooth((.075-abs(x-.275+.301*(y-1.148)))/.060)
        w *= smooth((.136-abs(y-b))/.06)
        dz = (w*plane+(1-w)*lift(x,y))*smooth((y-.968)/.048)*smooth((z-.162)/.063)
        # Roll the last station over the spinner, leaving the inlet ledges still.
        dy_roll = .009*smooth((y-1.895)/.089)*smooth((z-.138)/.067)
        dy_roll *= np.maximum(1-(x/.207)**2,0)**2
        return np.column_stack((x,y+dy_roll,z+dz))

    paths = [name[9:] for name in meshes if name.startswith((
        "Airframe/NoseCowling", "Airframe/NoseBowl/", "Airframe/Doors/Oil/",
        "Airframe/CowlHardware/", "Airframe/ExteriorHardware/Bowl"))]
    fair_section(meshes, paths, form)
    apron = meshes["Airframe/NoseCowlingWhite"]
    original = Cast(apron,2)
    for p,n in zip(apron.points[:2],apron.normals[:2]):
        # The shoe sits on the first course. Run from there to the upper
        # firewall seam with a horizontal start and the new exit slope.
        grid = p.reshape(8,33,3)
        a,b = grid[1],grid[-1]
        dy = b[:,1]-a[:,1]
        t = (grid[2:-1,:,1]-a[:,1])/dy
        fair = a[:,2]+(b[:,2]-a[:,2])*t*t*(3-2*t)+.116*dy*t*t*(1-t)
        grid[2:-1,:,2] += (fair-grid[2:-1,:,2])*smooth((.423-abs(b[:,0]))/.17)
        tangents = np.gradient(grid,axis=(0,1))
        normal = unit(np.cross(*tangents).reshape(-1,3))
        n[:] = np.where((normal*n).sum(1,keepdims=True)>0,normal,-normal)
    final = Cast(apron,2)
    for p in meshes["Airframe/CowlHardware/Fasteners"].points:
        uv = p.mean(0)[:2]
        if .98 < uv[1] < 1.021 and p[:,2].min()>.30:
            p += final.point(uv,1)-original.point(uv,1)


def fair_section(meshes, paths, section):
    """Apply the same displacement and inverse transpose on both sides of each cut."""
    for path in paths:
        mesh = meshes["Airframe/" + path]
        for points, normals in zip(mesh.points, mesh.normals):
            new = section(points)
            if np.array_equal(points, new):
                continue
            jac = np.stack([(section(points + d) - new)*1e6 for d in np.eye(3)*1e-6], 1)
            normals[:] = unit(np.linalg.solve(jac, normals[..., None])[..., 0])
            points[:] = new


def inlet_shoulders(meshes):
    """Blend the deck and its seal through the two measured outer shoulder seats.

    At y 1899 mm the two views of each screw agree on z 181–182 mm.
    Both sides of the detachable joint share the same fall toward the split.
    """
    paths = ("NoseBowl/WhitePaint", "NoseBowl/Fasteners", "NoseBowl/Seam",
             "NoseCowlingWhite", "NoseCowlingStripe", "CowlHardware/DoorSeal")
    fair_section(meshes, paths, bowl_split)
    for path in ("NoseBowl/WhitePaint", "NoseBowl/Baffle", "NoseBowl/HardRubber",
                 "NoseCowlingWhite", "CowlHardware/DoorSeal"):
        mesh = meshes["Airframe/" + path]
        for points, normals in zip(mesh.points, mesh.normals):
            x, y, z = points.T
            width = np.array([.069, .093, .074])
            delta = np.column_stack((abs(x)-.360, y-1.899, z-.203))
            t = np.maximum(0, 1 - np.sum((delta/width)**2, axis=1)*.36)
            delta[:, 0] *= np.sign(x)
            gradient = (.0217 * 1.44 * t[:, None]) * delta / width**2
            normals[:] = unit(normals - normals[:, 2:] * gradient / (1+gradient[:, 2:]))
            points[:, 2] -= .0217*t*t


def install(assembly):
    """Seat the measured runs and fittings on their fixed or moving hosts."""
    meshes = assembly.meshes
    inlet_shoulders(meshes)
    wall = cheek(meshes)
    deck = Cast(meshes["Airframe/NoseCowlingWhite"], 2)
    frames = assembly.group("Airframe/Rivets", "cabin_exterior")
    heads = Fasteners(frames("Rivet", "Frames"))
    cowl = assembly.group("Airframe/CowlHardware", "nose_cowling")
    hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    # Upper shoulder washers and crosses seen edge-on in 0437 and 0440.
    bowl = Cast(meshes["Airframe/NoseBowl/WhitePaint"], 1)
    crown = Cast(meshes["Airframe/NoseBowl/WhitePaint"], 2)
    for side in (-1, 1):
        for key in ("upperScrew", "shoulder"):
            x, y = bowl_seat(side, key, "shoulder")
            p, n = crown.seat((x, y), 1)
            hw("Brushed", "BowlWashers").bar(p - .0007*n, p + .0004*n, .0098, 20)
            stud(hw("Fasteners", "BowlDrives"), p, n, .0052)
    for index in range(1, 5):
        z, x = bowl_seat(0, f"lower.fastener{index}", "lower")
        p, n = bowl.seat((z, x), 1)
        stud(hw("Fasteners", "ChinScrews"), p, n, .0039)
    pitot_flange(assembly)
    baggage(assembly, wall, frames)
    supplemental_rows(frames, wall)
    features = survey()
    static_placard(hw, wall, features["P.placard.0"][0])
    for key, (uv, kind, radius, xy) in features.items():
        if kind == "button":
            oil_button(cowl, deck, uv, radius)
        if kind not in ("rivet", "screw", "tap"):
            continue
        side = -1 if key.startswith("P.") else 1
        host, sign = (deck, 1) if xy else (wall, side)
        p, n = host.seat(uv, sign)
        if sign * n[host.axis] <= 0:
            raise ValueError(f"Wrong face for {key}")
        if kind == "rivet":
            heads.head(p, n, radius)
        elif kind == "screw":
            stud(cowl("Fasteners"), p, n, radius)
        else:
            hw("Brushed").bar(p - .002 * n, p + .002 * n, radius, 24)
            hw("Oxide").bar(p, p + (.0025 if side < 0 else .021) * n, .0025, 10)
    for prefix, side, hand in (("P.", -1, "Left"), ("S.", 1, "Right")):
        marks = {k[2:]: v[0] for k, v in features.items() if k.startswith(prefix)}
        path = "Airframe/Doors/" + hand
        part = assembly.group(path, "cabin_exterior")
        door = Cast(meshes[path + "/CabinStripe"])
        door_latch(part, door, side, marks)
        skin_doors.hinges(part,hw,wall,side)
        for z,name in ((.195,"hingeUpper"),(-.254,"hingeLower")):
            pin = skin_doors.PIN*[side,1,1]+z*Z
            hinge_leaf(part, door, side, pin, marks, name)
        grab_handle(cowl, side, *(wall.point(marks[f"grip.{i}"], side) for i in (1, 0)))
        refuelling_plate(hw, wall, side, marks)
        splices(seams, wall, side, marks)
    paths = [name[9:] for name in meshes if name == "Airframe/NoseCowlingWhite"
             or name.startswith(("Airframe/Doors/Oil/", "Airframe/CowlHardware/"))]
    fair_section(meshes, paths, oil_crown)
    bonnet(meshes)

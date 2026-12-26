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
from skin_rivets import lap
from surfaces import Mesh, X, Y, Z, rounded


def drilling():
    """Revised positions on the final station drawing. Keep the survey IDs."""
    with (Path(__file__).resolve().parents[1] / "design/rows5.csv").open() as stream:
        return {r["id"]: (r["host"], .001*np.array([float(r["y_mm"]),float(r["z_mm"])]),
                          .001*float(r["radius_mm"])) for r in csv.DictReader(stream)}


def survey():
    """Read the fixed sheet locations, preserving feature IDs in fabrication order."""
    with (Path(__file__).resolve().parents[1] / "design/front_features.csv").open() as stream:
        marks = {}
        seats = drilling()
        for row in csv.DictReader(stream):
            key = row["id"]
            if key in marks or key[0] not in ("P", "S"):
                raise ValueError(f"Invalid survey ID {key}")
            xy = row["sheet"] == "fixed_deck" or row["sheet"] == "deck"
            chart = "dy_dz" if row["sheet"] == "hinge" else "xy" if xy else "yz"
            if row["chart"] != chart:
                raise ValueError(f"Wrong chart for {key}")
            uv = .001 * np.array([float(row["a_mm"]), float(row["b_mm"])])
            # Transfer the network picks onto the current pattern. The
            # survey used the earlier handle and step layout as its zero.
            if key.startswith("P.") and key.split(".")[1] in ("latch","pan","lock","handle"):
                uv += [-.023, .012]
            elif ".step." in key:
                uv += [.015, .002]
            elif row["kind"] == "button":
                uv += [0, .016]
            if row["kind"] == "rivet" and -.355 < uv[1] < .610:
                # Carry the jamb drill line onto the fixed bank. Keep a
                # 9 mm land for the dimpled head and the return bend.
                a,b = np.array(skin_doors.SHUT)[[0,3]]*.001
                uv[0] = max(uv[0], a[0]+(uv[1]-a[1])*(b[0]-a[0])/(b[1]-a[1])+.009)
            if key in seats and seats[key][0] == "front":
                uv = seats[key][1]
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
    extra = Fasteners(frames("Rivet","CheekAndQuarter"))
    for key,(host,uv,radius) in drilling().items():
        if host == "bag":
            marks[key] = uv
        elif key in ("bagBolt", "bagTop"):
            stud(fixed("Fasteners", "BaggageStuds"), *wall.seat(uv, -1),
                 .005 if key == 'bagTop' else .004, recessed=True)
        elif host in ("body","extra"):
            batch = heads if host == "body" else extra
            batch.head(*wall.seat(uv, -1), radius)
    luggage_latch(assembly.group(path, "cabin_exterior"), fixed, door, marks)


def pitot_flange(assembly):
    """Resolve 0432–0434 drive locations on the finished lower wing."""
    wing = Cast(assembly.meshes["Airframe/HighWingTrim"], 2)
    group = assembly.group("Airframe/WingHardware", "cabin_exterior")
    import wing_rows
    for r in wing_rows.records(-1,-1,('fastener',)):
        stud(group("Fasteners", "PitotBolts"), *wing.seat(wing_rows.xy(r,-1), -1), .0055)


def install(assembly):
    """Seat the measured runs and fittings on their fixed or moving hosts."""
    meshes = assembly.meshes
    wall = cheek(meshes)
    deck = Cast(meshes["Airframe/NoseCowlingWhite"], 2)
    frames = assembly.group("Airframe/Rivets", "cabin_exterior")
    heads = Fasteners(frames("Rivet", "Frames"))
    cowl = assembly.group("Airframe/CowlHardware", "nose_cowling")
    hw = assembly.group("Airframe/ExteriorHardware", "cabin_exterior")
    seams = assembly.group("Airframe", "cabin_exterior")("Seam", "LapJoints")
    # Upper shoulder washers and crosses seen edge-on in 0437 and 0440.
    bowl = Cast(meshes["Airframe/NoseBowl/WhitePaint"], 1)
    for z, x in ((.17128, -.35378), (.21091, -.25336), (.16227, .34081)):
        p, n = bowl.seat((z, x), 1)
        hw("Brushed", "BowlWashers").bar(p - .0007*n, p + .0004*n, .0098, 20)
        stud(hw("Fasteners", "BowlDrives"), p, n, .0052)
    pitot_flange(assembly)
    baggage(assembly, wall, frames)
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

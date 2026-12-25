"""Floor coverings, pockets and extinguisher common to both 172S cabins."""

import numpy as np
from cabin_stations import INCH, PANEL_ADVANCE, station
from surfaces import X, Y, Z, retaining_screw, rounded, smooth_curve, unit


def sill(y, z):
    """Interior half-width where the body turns under the instrument panel."""
    # Inner envelope at the step, in metres. Hold the full width at
    # elbow height and let the radius tighten below the pedal hinges.
    section = np.interp(z, [-.578, -.565, -.54, -.5, -.46, -.42, -.36, -.30, -.16],
                        [.31, .355, .386, .418, .438, .454, .473, .488, .506])
    behind = np.interp(y, [.60, .75, .85, .98], [.078, .046, .020, 0])
    return np.minimum(.506, section + behind)


def document_sleeves(part):
    """Pilot-side slip pockets in 0406 with a raised welt and a pale insert behind each window."""
    # Four corners in order from the near end of the opening, clockwise
    # as seen from the seat. The returns taper into the kick plate below.
    for rim, sleeve in (
        (((-422, 338, -329), (-422, 612, -295), (-422, 684, -524), (-422, 364, -518)),
         ((-406, 403.6, -370.4), (-406, 557, -351), (-406, 602, -479), (-406, 424.14, -481.63))),
        (((-431, 559, -284), (-437, 896, -235), (-421, 922, -480), (-433, 653, -538)),
         ((-416, 672, -350), (-416, 933, -368), (-416, 917, -480), (-416, 753, -508))),
    ):
        for inner, corners in enumerate((rim, sleeve)):
            a, b, c, d = np.array(corners) * .001
            rings = []
            for t in np.linspace(0., 1., 17):
                curve = np.sin(np.pi * t)
                bow = (.002 if inner else .011) * curve * X
                upper = (1 - t) * a + t * b + bow - (.002 if inner else .008) * curve * Z
                bottom = (1 - t) * d + t * c + bow
                inset = (.020 if inner else .015) * X
                rings.append([upper, bottom, bottom - inset, upper - inset])
            if inner:
                seams = part("Pocket", "SlipSeams")
                seams.loft(rings)
                path = [d, a, b, c]
                seams.sweep(path, .0015, X, 6)
            else:
                part("Pocket", "SlipPockets").loft(rings)
                rim_path = np.array([ring[0] for ring in rings])
                part("Retainer", "PocketWelts").sweep(rim_path, .0022, Z, 8)
                part("Retainer", "PocketWelts").sweep(rim_path - .026 * Z + .0005 * X, .00055, X, 6)
                part("Pocket").sweep([b, c], .0023, X, 8)
    # Opaque light backing seen through the sleeve. No text or loose sheets.
    for x, ends in ((-.402, ((406.32, -386.89, 424.01, -477.35), (544, -374, 577, -468))),
                    (-.412, ((726, -395, 752, -508), (905, -401, 915, -477)))):
        rim = []
        for a, b, c, d in ends:
            rim.append([(x, a / 1000, b / 1000), (x, c / 1000, d / 1000),
                        (x - .005, c / 1000, d / 1000), (x - .005, a / 1000, b / 1000)])
        part("Sleeve", "WindowBacking").loft(rim)


def pocket(part, leaf, side):
    """The pouch opens away from a flat kick plate. Both ends are turned in."""
    axes = (Y, -X, Z)
    # The pocket opens above the curved sill. Follow the same return
    # as the door liner so the lower corners cannot pierce the belly.
    plate = []
    for y in (.309, .495, .565, .60, .65, .70, .75, .80, .85, .947):
        base = np.interp(y, [.55, .70, .80], [-.536, -.527, -.542])
        z = np.r_[np.linspace(base, -.5, 3, endpoint=False), -.5, -.46, -.42, -.36, -.30, -.281]
        if side < 0:
            z[-1] = np.interp(y, [.309, .565, .59, .9, .947], [-.345, -.321, -.285, -.232, -.262])
            z[-2] = min(z[-1] - .012, -.300)
        x = np.minimum(.4575, sill(y, z) - .038)
        edge = np.column_stack([side * x, np.full_like(z, y), z])
        plate.append(np.vstack([edge, edge[::-1] + side * .013 * X])[::side])
    part("Pocket", "KickPlate").brow(plate, hard_sides=True)
    if side < 0:
        document_sleeves(part)
    loops = []
    rim = []
    for y in np.linspace(.346, .650, 35):
        t = (y - .346) / .304
        bow = max(0, np.sin(np.pi * t))
        top = -.346 + .024 * t - .027 * bow
        depth = top + .536
        u, v = rounded(.006, depth, .002, 2).T
        # The mouth bows inwards. Two oblique folds pull the corners
        # tight against the stitched lower edge.
        drop = .5 + v / depth
        drape = (.049 - .027 * drop) * bow**.7
        drape -= .010 * np.exp(-((drop - 1.15 * t) / .083)**2) * bow
        drape += .006 * np.exp(-((drop - 1.15 * t - .14) / .17)**2) * bow
        x = .455 - drape - .003 * np.sin(44 * v + 13 * t) * bow
        rim.append((side * (.455 - .049 * bow**.7), y, top))
        loops.append(np.column_stack((side * x + u, np.full_like(v, y), top - depth / 2 - v)))
    if side > 0:
        leaf("Pocket", "MapPockets").loft(loops)
        leaf("Pocket", "Piping").sweep(rim, .0046, Z, 7)
    support = leaf if side > 0 else part
    for y in ((.346, .646) if side > 0 else (.34, .620)):
        support("Pocket").box((side * .452, y, -.418), (.025, .016, .234 if side > 0 else .199), .009, 4, axes, .004)
        for z in (-.324 if y > .5 else -.342, -.523):
            p = np.array([side * .445, y, z])
            support("Alloy").revolve(p, -side * X, [(0, .007), (.002, .007), (.003, .005)], 16)
            support("Brass").bar(p - .003 * side * X, p - .0035 * side * X, .003, 16)
    for y, z in ((.668, -.300), (.921, -.319), (.806, -.514)):
        retaining_screw(part, np.array([side * min(.448, sill(y, z) - .038), y, z]), -side * X, .0026)
    floor_outlet(part, side)


def floor_outlet(part, side):
    """Carpet turns up around a five-slot grille on each side of the footwell."""
    # Centre at mid aperture height, half spans, skew of the plane and
    # rise of the upper band and screw centres, from the two floor views.
    if side > 0:
        x, y, z, w, h, dx, lean, rake, lip, stud = (
            383.7, 659.8, -551.1, 59.2, 19.7, -5.8, 3.1, 1.3, 6.1, 7.5)
    else:
        x, y, z, w, h, dx, lean, rake, lip, stud = (
            368.2, 660.8, -551.3, 54.9, 24.4, 3., 2.5, 2.2, 1.8, 1.5)

    def front(u, v):
        return .001 * np.array([side * (x + u * dx + v * lean), y + u * w + v * rake, z + v * h])

    # Keep a recessed felt backing visible between the four dividers.
    across = (front(1, 0) - front(0, 0)) / (.001 * w)
    up = (front(0, 1) - front(0, 0)) / (.001 * h)
    axes = (across, -X, up)
    for a, b in ((-1, -.66), (.66, 1 + lip / h)):
        part("HardRubber").box(front(0, .5 * (a + b)) + .002 * side * X,
                               (.002 * w, .004, .001 * h * (b - a)), .002, 2, axes)
    for u in (-.945, -.58, -.18, .18, .58, .945):
        p = front(u, 0)
        part("HardRubber").box(p + .002 * side * X, (.006, .004, .00134 * h), .001, 1, axes)
        if abs(u) > .9:
            retaining_screw(part, p + .001 * stud * Z, -side * X, .003)
    folds = []
    # Turn up inside the door card and finish behind the pocket.
    # The fold lies below the grille, clear of the fasteners at its ends.
    for station in (308, 497, 554, 595, 660, 724, 744, 773, 799, 864, 964):
        u = (station - y) / w
        blend = np.interp(station, [497, 595, 724, 799], [0, 1, 1, 0])
        root = np.interp(station, [308, 497, 595, 724, 799, 864, 964],
                         [368, 364, 358, 332, 324, 315, 305])
        top = np.interp(station, [497, 595, 724, 799], [-541, -509, -505, -518])
        base = np.interp(station, [660, 724, 780], [-582, -577, -566])
        profile = [(root, base), (root + 3, base + 6)]
        for level in (-571, -548, -518):
            width = x + u * dx + lean * (level - z) / h + 5
            t = (level + 583) / 74
            run = root + 4 + 24 * t
            profile.append((run + (width - run) * blend,
                            blend * level + (1 - blend) * (base + 8 + t * (top - base - 8))))
        edge = min(457, 1000 * sill(station * .001, top * .001) - 30)
        profile.append((edge, top))
        loop = np.array([(side * a, station, b) for a, b in profile])
        folds.append(.001 * np.vstack([loop, loop[::-1] + side * 3 * X])[::side])
    part("Carpet").brow(folds, hard_sides=True)
    if side < 0:
        edge = np.array([[-407, 363, -505], [-407, 425, -512], [-409, 544, -525],
                         [-409, 592, -518], [-407, 639, -511], [-402, 744, -508]]) * .001
        part("Carpet", "CarpetReturn").loft([
            [p, p - .012 * X, p - .012 * X - .048 * Z, p + .023 * X - .067 * Z][::-1]
            for p in edge])
        part("Binding", "CarpetWelt").sweep(edge, .0026, X, 8)
        retaining_screw(part, edge[1] - .002 * Y - .022 * Z + .015 * X, X, .004)


def extinguisher(assembly):
    """Longitudinal bottle clamped between the inboard seat rails (0418–0419)."""
    part = assembly.group("Cabin/Extinguisher")
    c = np.array([-.0017, -.0042, -.5388])
    # The foot lies below the neck. Rotate the bands and decals with the
    # bottle and let the tray remain flat against the carpet.
    slope = .0585
    along = (Y + slope * Z) / np.hypot(1, slope)
    radial = np.cross(X, along)
    part("FuelCapRed", "Bottle").revolve(c, along, [
        (-.076, .028), (-.075, .034), (-.070, .038), (-.067, .039), (.098, .039),
        (.108, .0375), (.115, .034), (.120, .029), (.124, .021), (.132, .014), (.143, .014)
    ], 40)
    part("Ivory").revolve(c, along, [(-.0205, .0393), (.0535, .0393), (.0535, .038),
                                  (-.0205, .038)], 32, True)
    # A red pressed cradle with upturned cheeks. On the port side
    # the flange is visible in 0418 below the strap and valve.
    part("FuelCapRed", "Cradle").box(c + .024 * Y - .041 * Z, (.067, .214, .007), .003, 3)
    for side in (-1, 1):
        loops = []
        for y, x, z, h in ((-.065, .030, -.029, .020), (.022, .039, -.023, .035),
                           (.082, .039, -.014, .054), (.106, .037, -.017, .044),
                           (.128, .035, -.016, .038), (.143, .031, -.014, .028)):
            u, v = rounded(.003, h, .001, 2).T
            loops.append(c + side * x * X + y * Y + z * Z + np.outer(u, X) + np.outer(v, Z))
        part("FuelCapRed", "Cradle").loft(loops[::-1])
        for y in (.122, .136):
            pin = c + side * (.037 - (y - .122) * .23) * X + y * Y - .008 * Z
            part("Brushed").bar(pin - side * .004 * X, pin + side * .002 * X, .0042, 12)
    p = c + .0708 * along
    part("AnodizedBlack").revolve(p, along, [(-.009, .041), (.009, .041), (.009, .038), (-.009, .038)], 32, True)
    latch = p - .030 * X + .035 * radial + .004 * Y
    part("Brushed").box(latch, (.016, .023, .006), .002, 2, bevel=.001)
    part("Retainer").bar(latch, latch + .005 * Z, .003, 8)
    part("Brushed").bar(latch - .009 * along, latch + .009 * along, .004, 16)
    for edge in (-.007, .007):
        part("Alloy").bar(p + edge * Y + .041 * radial - .012 * X,
                          p + edge * Y + .041 * radial + .012 * X, .002, 10)
    # The toggle stands away from the band. Two rolled bars run over
    # its ears and turn in at the ends (0419).
    for edge in (-.008, .007):
        crown = p + edge * along
        curve = [crown + .044 * (np.sin(t) * X + np.cos(t) * radial)
                 for t in np.linspace(-.58, .44, 12)]
        part("Brushed").sweep(curve, .0018, Y, 8)
    for offset in (-.018, -.003, .012):
        pin = p + offset * X + (.043 - 12 * offset**2) * radial
        part("Alloy").bar(pin - .008 * along, pin + .008 * along, .0023, 8)
    part("AnodizedBlack").revolve(c, along, [(.0536, .0395), (.0618, .0395),
        (.0618, .038), (.0536, .038)], 24, True)
    # Narrow wire bail and rolled foot, visible between the rails in 0419.
    p = c - .069 * along
    part("Alloy").revolve(p, along, [(-.004, .04), (.004, .04), (.004, .037),
                                (-.004, .037)], 32, True)
    bail = [p + .041 * (np.cos(a) * X + np.sin(a) * radial) for a in np.linspace(0, np.pi, 23)]
    part("Brushed").sweep(bail, .0016, Y, 8)
    # The keeper and its bent spring cross the crown of the foot
    # with a hooked end on the port side.
    keeper = [(20.9, -506.6), (19.7, -501.8), (17.3, -501.5), (15.8, -504.3),
              (2.3, -499.9), (-9.3, -499.1), (-19.8, -501.4), (-26.8, -502.5)]
    curve = [.001 * np.array([x, -78., z]) for x, z in keeper]
    part("Chrome").sweep(smooth_curve(curve, 25), .00135, Y, 8)
    for x, z in ((.018, -.506), (-.018, -.503)):
        part("Brushed").bar((x, -.078, z), (x, -.069, z - .004), .0025, 12)
    wire = [(-.021, -.077, -.507), (-.0314, -.078, -.5164),
            (-.0413, -.078, -.5135), (-.047, -.078, -.5117)]
    part("Alloy").sweep(smooth_curve(wire, 14), .0011, Y, 8)
    bottle_print(assembly, c, along, radial)
    valve = np.array([-.0013, .1465, -.534])
    part("Alloy").bar(valve - .016 * Y, valve + .019 * Y, .014, 20)
    part("Brushed").bar(valve, valve - .027 * X + .009 * Y + .003 * Z, .009, 6, tip=.007)
    part("Brushed").bar(valve - .026 * X + .009 * Y + .003 * Z,
                        valve - .0345 * X + .010 * Y + .006 * Z,
                        .007, 16, tip=.0065)
    part("Alloy").bar(valve, valve + .028 * Z, .009, 16)
    gauge = valve + .0302 * Z + .0007 * Y - .0003 * X
    part("Brushed").revolve(gauge, Z, [(0, .019), (.009, .019), (.011, .017),
                                      (.011, .015), (0, .015)], 32, True)
    part("RedJewel").bar(gauge, gauge + .008 * Z, .015, 32)
    part("Red").bar(gauge + .008 * Z, gauge + .009 * Z, .014, 32)
    # Raised rim of the gauge and black sleeve at the discharge opening.
    part("Alloy").revolve(gauge, Z, [(.010, .018), (.012, .017), (.012, .015),
                                     (.010, .015)], 28, True)
    end = valve - .0345 * X + .010 * Y + .006 * Z
    part("Retainer").bar(end + .002 * X, end - .001 * X, .0069, 16)
    for t in np.linspace(-2.6, 2.6, 18):
        r = np.cos(t) * X + np.sin(t) * Y
        part("Ivory").bar(gauge + .0091 * Z + .011 * r, gauge + .0091 * Z + .013 * r, .00036, 5)
    part("Brass").revolve(gauge, Z, [(.009, .014), (.010, .014), (.010, .013),
                                     (.009, .013)], 24, True)
    part("Brass").bar(gauge + .009 * Z, gauge + .010 * Z, .006)
    part("Selector").bar(gauge + .010 * Z, gauge + .010 * Z + .006 * X + .011 * Y, .0007, 7)
    part("Retainer").sweep(smooth_curve([valve + .0249 * X + .0316 * Z + .0006 * Y,
        valve + .035 * X + .029 * Z + .008 * Y, valve + .025 * X + .031 * Y,
        valve + .019 * X + .024 * Y], 16), .001, Z, 7)
    # The cast handle flares around the pivot and bends away from the shell.
    grip = (
        (-.0117, .027, .0025, .013, .010), (-.010, .027, .005, .016, .012),
        (.017, .024, .005, .024, .012), (.031, .025, .003, .015, .010),
        (.058, .037, .000, .012, .009), (.0654, .039, -.0022, .013, .010),
        (.070, .043, -.004, .010, .008))
    part("Brushed").loft([valve + x * X + np.outer(y + a, Y) + np.outer(z + b, Z)
                           for x, y, z, w, h in grip for a, b in [rounded(w, h, .003, 2).T]])
    for x in (-.006, .012):
        pin = valve + x * X + .024 * Y + .010 * Z
        part("Alloy").bar(pin - .007 * Z, pin + .002 * Z, .003, 12)
    # Lugs on the collar wrap around the underside of the discharge head.
    for side in (-1, 1):
        lug = c + .116 * along + .029 * side * X - .018 * radial
        part("FuelCapRed", "Bottle").bar(lug - .014 * side * X, lug + .006 * side * X, .009, 14)
        part("Brushed").bar(lug + .006 * side * X, lug + .008 * side * X, .004, 12)
    part("Alloy").sweep(smooth_curve([valve + .015 * X + .015 * Y + .009 * Z,
        valve + .021 * X + .014 * Z, valve + .045 * X - .021 * Y + .010 * Z,
        c + .046 * X + .067 * Y], 14), .005, Z, 8)


def bottle_print(assembly, c, along, up):
    """Wrap the legible parts of the two operating lines in 0419 around the neck."""
    for i, words in enumerate(("START BACK 8 FEET\nAIM AT BASE OF FIRE",
                               "SQUEEZE LEVER\nSWEEP SIDE TO SIDE")):
        path = f"Cabin/Extinguisher/Instructions{i}"
        assembly.metadata[path] = "Ivory", "display_surface", (), words
        points, uv, faces = [], [], []
        # Both rim endpoints lead each strip for the atlas aspect ratio.
        order = [(0, 0), (16, 0), (16, 1), (0, 1)]
        order.extend((col, end) for col in range(1, 16) for end in (0, 1))
        for col, edge in order:
            angle = (col - 8) * .116
            radial = np.cos(angle) * up - np.sin(angle) * X
            points.append(c + .0399 * radial + (.037 - .026 * i - .019 * edge) * along)
            uv.append((col / 16, 1 - edge))
        for col in range(16):
            a, b, d, e = (order.index(pair) for pair in
                          ((col, 0), (col + 1, 0), (col + 1, 1), (col, 1)))
            faces.extend([(a, b, d), (a, d, e)])
        assembly.meshes[path].add(points, faces)
        assembly.uvs[path] = uv


def linkage(part):
    """Visible above the pilot's pedals in 0406, forward of the switch bank."""
    # 0406 shows the fabric stopping at a torn edge below the upper
    # mounting channels. Place the foil behind the pulley and air ducts.
    part("DoorTrim", "FireLiner").box((-.218, .963, -.147), (.448, .012, .133), .005, 3)
    rng = np.random.default_rng(406)
    rim = []
    for x in np.linspace(-.440, -.006, 65):
        z = -.208 + .004 * np.sin(82 * x) + rng.uniform(-.002, .002)
        rim.append([(x, .956, z + .008), (x, .943, z + .005), (x, .947, z - .012), (x, .959, z - .008)])
    part("Insulation", "FoamEdge").loft(rim)
    for x in (-.412, -.297, -.143):
        part("Alloy", "Channels").box((x, .948, -.141), (.024, .009, .121), .003, 2)
        retaining_screw(part, (x, .943, -.186), -Y, .003)
    part("Brushed").bar((-.426, .929, -.188), (-.013, .929, -.188), .004)
    for path in ([(-.383, .904, -.223), (-.385, .874, -.194), (-.395, .834, -.134),
                  (-.404, .810, -.078)], [(-.427, .869, -.226), (-.434, .838, -.196),
                                        (-.448, .800, -.173), (-.448, .776, -.157)]):
        path = smooth_curve(path, 41)
        part("HardRubber", "Ducts").sweep(path, .020, X, 16)
        for p, q in zip(path[::2], path[1::2]):
            part("Oxide", "DuctRibs").bar(p, p + .0009 * (q - p) / np.linalg.norm(q - p), .0206, 16)
    hub = np.array([-.170, .883, -.194])
    part("Retainer").revolve(hub, -Y, [(-.008, .051), (.004, .051), (.006, .049),
                                      (.006, .033), (.009, .029)], 36)
    for radius in (.032, .045):
        ring = [hub + radius * (np.cos(t) * X + np.sin(t) * Z) - .007 * Y
                for t in np.linspace(0, 2 * np.pi, 37)]
        part("HardRubber").sweep(ring, .0012, Y, 6)
    part("Alloy").bar(hub, hub - .016 * Y, .004)
    part("BluedSteel").bar(hub - .011 * Y, hub - .047 * X - .011 * Y - .042 * Z, .012)
    for dx in (-.080, -.044, -.021):
        p = hub + dx * X + .012 * Y
        part("BluedSteel").bar(p - .049 * Z, p + .103 * Z, .005)
        part("Oxide").bar(p - .024 * Z, p + .033 * Z, .008)
    part("Brass").box(hub - .096 * X - .026 * Z, (.048, .012, .011), .003)
    for dx in (-.086, -.074):
        part("Brass").bar(hub + dx * X - .051 * Z, hub + (dx - .019) * X + .107 * Z, .002)
    part("Alloy").bar(hub - .051 * Z, hub - .051 * Z + .134 * X, .0017, 8)
    part("Alloy").bar(hub + .032 * X - .041 * Z, hub + .153 * X + .056 * Z, .001, 8)
    part("Oxide").bar((-.250, .883, -.244), (-.217, .812, -.535), .0021, 10)


def quilting(part):
    """Padded horizontal courses sweep from the toe board up the firewall."""
    loops = []
    # Follow the inner section at Y 980 mm. Width tapers sharply over
    # the last 40 mm of the rounded lower corner by the step.
    for u in np.r_[np.linspace(-1., -.012, 9), np.linspace(.0, 1., 9)]:
        face = []
        for z in np.linspace(-.567, -.215 if u < 0 else -.096, 54):
            radius = np.interp(z, [-.548, -.538, -.52, -.50, -.45, -.38, -.32],
                               [.337, .351, .374, .391, .421, .449, .466])
            x = u * radius
            rib = np.sin(np.pi * (z + .585 + .002 * np.sin(32 * x)) / .083)**2
            pad = rib**.45 * (.015 + .002 * np.cos(51 * x + z * 29))
            # Keep the full rudder sweep clear of the padded face.
            face.append((x, .967 - pad * np.interp(z, [-.358, -.31],
                                                    [.44, 1.]), z))
        loops.append([(x, .980, z) for x, _, z in face] + face[::-1])
    part("Quilt", "Firewall").brow(loops, hard_sides=True)
    # The visible quilt ends below the cable runs. Behind the pad the
    # plain fire bulkhead continues to the folded underside of the deck.
    cover = part("Charcoal", "FirewallTop")
    cover.box((0., .986, .008), (.925, .010, .458))
    cover.box((0., .816, .228), (.922, .346, .013))
    # Flat dark metal with a narrow lip around the pedal stems. The
    # quilted vinyl stops at the firewall above the foot plates.
    for side in (-1, 1):
        x = side * .231
        part("Scuffed", "ToeBoard").box((x, .855, -.562), (.261, .005, .200),
                                         .009, 3, (X, Z, -Y), .003)
        for dx in (-.078, .078):
            part("Tread").box((x + dx, .879, -.558), (.048, .004, .110), .004, 2, (X, Z, -Y))
        for dy in np.linspace(.760, .949, 38):
            part("Tread", "ToeRibs").bar((x - .128, dy, -.559), (x + .128, dy, -.559), .00065, 5)
        for dx in (-.124, 0, .124):
            retaining_screw(part, (x + dx, .760, -.559), Z, .0025)


def thresholds(part, side):
    """Metal pinch strip, painted lip and welt up the side of the carpet."""
    # The five visible heads in 0418 at X -456 give Z -506 ±1 mm.
    path = []
    for y in (-.573, -.38, .03, .204, .316):
        path.append([(side * x, y, z) for x, z in (
            (.465, -.478), (.460, -.480), (.456, -.498), (.455, -.518),
            (.453, -.520), (.451, -.519), (.451, -.516), (.452, -.514),
            (.454, -.497), (.459, -.477), (.465, -.476))])
    part("Runner", "Threshold").loft(path[::side])
    for y in np.arange(-.128, .306, .0328):
        retaining_screw(part, (side * .455, y, -.504), -side * X, .0035)
    part("Binding", "Welt").bar([side * .449, -.574, -.524],
                                 [side * .449, .317, -.524], .004, 12)


def yarn_ends(part):
    """Scatter short light slubs among the dark woven yarns between the tracks."""
    rng = np.random.default_rng(6418)
    count = 13800
    x = rng.uniform(-.359, .359, count)
    y = rng.uniform(-.505, .537, count)
    direction = rng.uniform(0, np.pi * 2, count)
    strand = np.column_stack([np.cos(direction), np.sin(direction), np.zeros(count)])
    u = rng.uniform(.00023, .0011, (count, 1)) * strand
    v = rng.uniform(.00012, .00040, (count, 1)) * np.cross(Z, strand)
    centre = np.column_stack([x, y, np.full(count, -.58065)])
    faces = np.arange(3 * count).reshape(-1, 3)
    points = np.stack([centre - u - v, centre + u, centre - u + v], axis=1)
    part("Slub", "YarnEnds").add(points, faces, np.tile(Z, (3 * count, 1)))


def heel_pad(part, x, width, rear, front):
    """Carry the rounded edge and the transverse ribs over the toe-board rise."""
    def surface(y):
        return -.57675 + .007 * np.clip((y - .652) / .072, 0., 1.)

    # The carpet rises through the front of a flat pad. Use a row at
    # the bend and round the four corners in plan as well as in section.
    radius = .012
    loops = []
    for y in np.r_[rear + np.array([0., .001, .003, .006, .012]),
                   .648, .652, .656, front - np.array([.012, .006, .003, .001, 0.])]:
        inset = max(radius - min(y - rear, front - y), 0.)
        span = width - 2 * (radius - np.sqrt(max(radius**2 - inset**2, 0.)))
        u, v = rounded(span, .005, .0018, 3).T
        loops.append(np.column_stack((x + u, np.full_like(u, y), surface(y) - .0025 - v)))
    part("Scuffed", "HeelMats").loft(loops)
    for y in np.linspace(rear + .015, front - .015, 10):
        part("Scuffed", "MatRibs").box((x, y, surface(y)), (width - .031, .003, .0016),
                                        .0007, 2, bevel=.00055)
    rim = rounded(width - .009, front - rear - .009, .009, 6)
    path = []
    for (u, v), (u1, v1) in zip(rim, np.roll(rim, -1, axis=0)):
        y = v + (rear + front) * .5
        path.append((x + u, y, surface(y)))
        if abs(v1 - v) > .1:
            path.append((x + u1, .652, surface(.652)))
    part("Scuffed", "MatRibs").sweep(np.array(path), .001, Z, 6, closed=True)


def build(assembly, part):
    # The two fixed sill strips close off the cavity below the moving
    # door cards. Each channel dips behind the front corner of the step.
    for side in (-1, 1):
        part("DoorTrim", "Sills").box((side * .489, -.116, -.395),
                                      (.039, .894, .024), .009, 3)
        part("Retainer", "SillsMetal").box((side * .492, -.116, -.383),
                                           (.025, .895, .003), .001, 2)
        thresholds(part, side)
        wall = []
        for y, base, x in ((-.590, -.557, .453), (-.39, -.552, .454),
                           (.052, -.546, .451), (.329, -.543, .448)):
            wall.append([(side * u, y, v) for u, v in
                         ((.493, -.397), (.473, -.397), (.458, -.483), (.452, -.522),
                          (x - .011, base - .005), (x + .002, base), (.468, -.516))])
        part("Carpet", "SillRiser").loft(np.array(wall)[:, ::-side])
    # Rise onto the metal toe boards ahead of the heel pads.
    carpet = []
    # Fig 6-4 stars span the flat carpet between the rising turns. The
    # narrow section at the doorpost is aft of the moving seat trucks.
    for y, width, height, shoulder, turn in (
            (-1.218, .323, -.468, .406, .012),
            (station(90), 12.5 * INCH, -.478, .431, .021),
            (-.992, .421, -.529, .446, .015),
            (station(76), .451, -.5662, .459, .027),
            (station(73), 18 * INCH, -.570, .466, .027),
            (station(65.33), 14.75 * INCH, -.581, .462, .029),
            (-.335, .425, -.581, .460, .029),
            (.070, .427, -.581, .456, .034),
            (station(35), 17 * INCH, -.581, .453, .040),
            (.400 + PANEL_ADVANCE, .370, -.581, .448, .040),
            (station(16.66), .366, -.581, .380, .008),
            (.652 + PANEL_ADVANCE, .366, -.581, .376, 0.),
            (.724 + PANEL_ADVANCE, .339, -.574, .349, 0.),
            (.784 + PANEL_ADVANCE, .350, -.565, .360, 0.),
            (.852 + PANEL_ADVANCE, .349, -.565, .359, 0.),
            (.902 + PANEL_ADVANCE, .338, -.565, .348, 0.),
            (.966 + PANEL_ADVANCE, .316, -.565, .326, 0.)):
        edge = shoulder - width
        line = np.array([(-width - edge, y, height + turn), (-width, y, height),
                         (width, y, height), (width + edge, y, height + turn)])
        carpet.append(np.vstack([line, line[::-1] - .004 * Z]))
    part("Carpet").brow(carpet, hard_sides=True)
    yarn_ends(part)
    # The passenger floor rises to the forward face of the baggage liner.
    part("Carpet").box((0, -1.195, -.392), (.821, .053, .193), .014)
    structure(assembly)
    quilting(part)
    linkage(part)
    # Pilot corners in 0395 and 0406, passenger outline from 0395.
    heel_pad(part, -.2431, .2126, .571, .722)
    heel_pad(part, .2452, .208, .578, .724)
    extinguisher(assembly)


def structure(assembly):
    """Stationed structure behind the upholstery and quilt, in cabin metres."""
    part = assembly.group("Cabin/Structure")
    lower = station(0.)
    upper = station(3.375)
    # MM 6-15-00 specifies the two faces, the ramp height is approximate.
    plate = part("Charcoal", "FirewallStep")
    section = [(lower, -.478), (lower, -.135), (upper, -.008), (upper, .389)]
    for (y0, z0), (y1, z1) in zip(section, section[1:]):
        plate.loft([[(x, y, z) for y, z in
                     ((y0, z0), (y1, z1), (y1 - .002, z1), (y0 - .002, z0))]
                    for x in (-.33, .33)])
    # The inspection covers in MM 6-20-02 belong below the carpet.
    # Use the numbered frames, with estimated spans, pitches and gauges.
    boards = part("Runner", "Floorboards")
    frames = part("Oxide", "FloorFrames")
    screws = part("Brushed", "Fasteners")
    stations = (8.125, 16.66, 27.03, 44., 56.70, 65.33, 80., 90.)
    sections = []
    for fs, half, top in zip(stations, (.306, .348, .383, .392, .383, .361, .365, .301),
                             (-.573, -.586, -.586, -.586, -.586, -.586, -.563, -.49),
                             strict=True):
        y = station(fs)
        sections.append((y, half, top))
        frames.box((0., y, top - .010), (2 * half, .016, .016))
        for x in np.linspace(-half + .03, half - .03, 9):
            screws.bar((x, y, top - .002), (x, y, top + .0006), .0032, 6)
    # MM 119, paired outboard and occasional centre access covers.
    # Fractional stations and diameters are inferred from the layout.
    covers = (((.5, .49),), ((.5, .34), (.5, .76)),
              ((.18, .61), (.37, 0.), (.54, .61), (.82, .61), (.82, 0.)),
              ((.48, .61), (.48, 0.)), ((.55, .28),), ((.75, .26),),
              ((.50, .67), (.78, 0.)))
    for j, (a, b) in enumerate(zip(sections, sections[1:])):
        for side in (-1, 1):
            boards.loft([[(side * u, y + dy, z + dz)
                          for u, dz in ((.001, -.002), (w, -.002), (w, 0.), (.001, 0.))][::side]
                         for (y, w, z), dy in ((a, -.00045), (b, .00045))])
        up = unit((b[2] - a[2]) * Y + (a[0] - b[0]) * Z)
        for t, offset in covers[j]:
            y, w, z = np.array(a) + t * (np.array(b) - a)
            for side in ((-1, 1) if offset else (0,)):
                center = np.array([side * w * offset, y, z])
                boards.bar(center, center + .00065 * up, .044, 12)

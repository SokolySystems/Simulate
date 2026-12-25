"""Floor coverings, pockets and extinguisher common to both 172S cabins."""

import numpy as np
from surfaces import X, Y, Z, retaining_screw, rounded, smooth_curve


def sill(y, z):
    """Interior half-width where the body turns under the instrument panel."""
    # Inner envelope at the step, in metres. Hold the full width at
    # elbow height and let the radius tighten below the pedal hinges.
    section = np.interp(z, [-.578, -.565, -.54, -.5, -.46, -.42, -.36, -.30, -.16],
                        [.31, .355, .386, .418, .438, .454, .473, .488, .506])
    behind = np.interp(y, [.60, .75, .85, .98], [.078, .046, .020, 0])
    return np.minimum(.506, section + behind)


def document_sleeves(part):
    """Pilot-side slip pockets in 0406 with a raised welt around each empty sleeve."""
    # Four corners in order from the near end of the opening, clockwise
    # as seen from the seat. The returns taper into the kick plate below.
    for rim, sleeve in (
        (((-422, 338, -329), (-422, 612, -290), (-422, 684, -524), (-422, 364, -529)),
         ((-407, 409, -389), (-407, 547, -375), (-407, 582, -475), (-407, 426, -482))),
        (((-431, 559, -284), (-437, 909, -291), (-421, 922, -480), (-433, 653, -538)),
         ((-418, 728, -396), (-418, 911, -403), (-418, 917, -480), (-418, 753, -508))),
    ):
        for inner, corners in enumerate((rim, sleeve)):
            a, b, c, d = np.array(corners) * .001
            rings = []
            for t in np.linspace(0., 1., 17):
                curve = np.sin(np.pi * t)
                bow = (.003 if inner else .009) * curve * X
                upper = (1 - t) * a + t * b + bow - (.002 if inner else .008) * curve * Z
                bottom = (1 - t) * d + t * c + bow
                inset = (.020 if inner else .015) * X
                rings.append([upper, bottom, bottom - inset, upper - inset])
            if inner:
                seams = part("Pocket", "SlipSeams")
                seams.loft(rings)
                path = [d - .002 * Y, a - .002 * Y + .016 * Z,
                        b + .002 * Y + .016 * Z, c + .002 * Y]
                seams.sweep(path, .0015, X, 6)
            else:
                part("Pocket", "SlipPockets").loft(rings)
                part("Pocket").sweep([ring[0] for ring in rings], .0032, Z, 8)


def pocket(part, leaf, side):
    """The pouch opens away from a flat kick plate. Both ends are turned in."""
    axes = (Y, -X, Z)
    # The pocket opens above the curved sill. Follow the same return
    # as the door liner so the lower corners cannot pierce the belly.
    plate = []
    for y in (.309, .495, .565, .60, .65, .70, .75, .80, .85, .947):
        base = np.interp(y, [.55, .70, .80], [-.536, -.527, -.542])
        z = np.r_[np.linspace(base, -.5, 3, endpoint=False), -.5, -.46, -.42, -.36, -.30, -.281]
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
    for y in (.346, .646):
        support("Pocket").box((side * .452, y, -.418), (.025, .016, .234), .009, 4, axes, .004)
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
            368.2, 658.2, -547.4, 54.9, 24.4, 3., 2.5, 2.2, 1.8, 1.5)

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


def extinguisher(assembly):
    """Longitudinal bottle clamped between the inboard seat rails (0418–0419)."""
    part = assembly.group("Cabin/Extinguisher")
    c = np.array([.0003, -.0042, -.5388])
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
    part("Retainer").box(c + .024 * Y - .041 * Z, (.067, .214, .007), .003, 3)
    p = c + .0708 * along
    part("Alloy").revolve(p, along, [(-.009, .041), (.009, .041), (.009, .038), (-.009, .038)], 32, True)
    latch = p - .037 * X + .024 * radial
    part("Brushed").box(latch, (.016, .023, .006), .002, 2, bevel=.001)
    part("Retainer").bar(latch, latch + .005 * Z, .003, 8)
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
    part("Alloy").sweep([p + .042 * (np.sin(t) * X + np.cos(t) * radial)
                         for t in np.linspace(-.38, .38, 10)], .0027, Y, 8)
    for side, end in ((-1, -1), (1, 0)):
        q = bail[end] + .009 * side * X + .021 * Y
        part("Brushed").bar(bail[end], q, .0016, 8)
        part("Brushed").bar(q, q + .010 * side * X, .0016, 8)
    part("Brushed").sweep(bail, .0016, Y, 8)
    bottle_print(assembly, c, along, radial)
    valve = np.array([0., .147, -.536])
    part("Alloy").bar(valve - .016 * Y, valve + .019 * Y, .014, 20)
    part("Brushed").bar(valve, valve - .027 * X + .009 * Y + .003 * Z, .009, 6, tip=.007)
    part("Brushed").bar(valve - .026 * X + .009 * Y + .003 * Z,
                        valve - .036 * X + .013 * Y + .004 * Z,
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
    end = valve - .036 * X + .013 * Y + .004 * Z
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
        (.058, .037, .000, .012, .009), (.0654, .039, -.0022, .013, .010))
    part("Brushed").loft([valve + x * X + np.outer(y + a, Y) + np.outer(z + b, Z)
                           for x, y, z, w, h in grip for a, b in [rounded(w, h, .003, 2).T]])
    pin = valve + .012 * X + .024 * Y + .011 * Z
    part("Alloy").bar(pin - .007 * Z, pin + .014 * Z, .004, 12)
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
    for branch in (0, 1):
        u = np.linspace(0, 1, 84)
        path = smooth_curve([(-.383, .934, -.247), (-.388 - .045 * branch, .898, -.215),
                             (-.399 - .046 * branch, .856, -.154),
                             (-.405 - .041 * branch, .798, -.115)], len(u))
        part("HardRubber", "Ducts").sweep(path, .020 + .0014 * np.cos(2 * np.pi * 20 * u), X, 14)
    hub = np.array([-.202, .883, -.207])
    part("Retainer").revolve(hub, -Y, [(-.008, .047), (.004, .047), (.006, .046),
                                      (.006, .031), (.009, .029)], 32)
    part("Alloy").bar(hub, hub - .014 * Y, .004)
    part("BluedSteel").bar(hub - .011 * Y, hub - .047 * X - .011 * Y - .042 * Z, .010)
    for dx in (-.096, -.044, -.021):
        p = hub + dx * X + .025 * Y
        part("BluedSteel").bar(p - .104 * Z, p + .103 * Z, .007)
        part("Brushed").bar(p - .024 * Z, p + .033 * Z, .009)
    part("Brass").box(hub - .073 * X, (.052, .009, .019), .003)
    part("Alloy").bar(hub - .047 * Z, hub - .059 * Z + .183 * X, .0016, 8)


def quilting(part):
    """Padded horizontal courses sweep from the toe board up the firewall."""
    loops = []
    # Follow the inner section at Y 980 mm. Width tapers sharply over
    # the last 40 mm of the rounded lower corner by the step.
    for u in np.linspace(-1., 1., 17):
        face = []
        for z in np.linspace(-.548, -.096, 54):
            radius = np.interp(z, [-.548, -.538, -.52, -.50, -.45, -.38, -.32],
                               [.337, .351, .374, .391, .421, .449, .466])
            x = u * radius
            rib = np.sin(np.pi * (z + .585 + .002 * np.sin(32 * x)) / .083)**2
            pad = rib**.45 * (.015 + .002 * np.cos(51 * x + z * 29))
            face.append((x, .967 - pad, z))
        loops.append([(x, .980, z) for x, _, z in face] + face[::-1])
    part("Quilt", "Firewall").brow(loops, hard_sides=True)
    # Flat dark metal with a narrow lip around the pedal stems. The
    # quilted vinyl stops at the firewall above the foot plates.
    for side in (-1, 1):
        x = side * .239
        part("Scuffed", "ToeBoard").box((x, .855, -.562), (.237, .005, .178),
                                         .009, 3, (X, Z, -Y), .003)
        for dx in (-.078, .078):
            part("Tread").box((x + dx, .879, -.558), (.048, .004, .091), .004, 2, (X, Z, -Y))
        for dx in (-.112, 0, .112):
            retaining_screw(part, (x + dx, .771, -.559), Z, .0025)


def thresholds(part, side):
    """Metal pinch strip, painted lip and welt up the side of the carpet."""
    # The five visible heads in 0418 at X -456 give Z -506 ±1 mm.
    path = []
    for y in (-.573, -.38, .03, .204, .316):
        path.append([(side * x, y, z) for x, z in (
            (.465, -.478), (.460, -.480), (.456, -.498), (.455, -.518),
            (.453, -.520), (.451, -.519), (.450, -.516), (.452, -.514),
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
    for y, width, height in ((-1.218, .403, -.478), (-.992, .437, -.529), (-.827, .448, -.566),
                             (-.535, .417, -.581), (.10, .388, -.581), (.4, .370, -.581), (.652, .366, -.581),
                             (.724, .339, -.574), (.784, .350, -.565), (.852, .349, -.565),
                             (.902, .338, -.565), (.966, .316, -.565)):
        # The level centre turns up behind the outer track before it
        # reaches the kick wall. Keep thickness along that return.
        turn = np.interp(y, [-1.218, -.992, -.535, .10, .4, .652], [0, .002, .027, .036, .040, 0])
        edge = np.interp(y, [-1.218, -.992, -.535, .10, .4, .652], [.01, .015, .051, .069, .078, .01])
        line = np.array([(-width - edge, y, height + turn), (-width, y, height),
                         (width, y, height), (width + edge, y, height + turn)])
        carpet.append(np.vstack([line, line[::-1] - .004 * Z]))
    part("Carpet").brow(carpet, hard_sides=True)
    yarn_ends(part)
    # The passenger floor rises to the forward face of the baggage liner.
    part("Carpet").box((0, -1.195, -.392), (.821, .053, .193), .014)
    quilting(part)
    linkage(part)
    for side, x in ((-1, -.2452), (1, .2452)):
        part("Scuffed", "HeelMats").box((x, .651, -.579), (.208, .005, .146), .014, 4,
                                        (X, Z, -Y), .0018)
        for y in np.linspace(.593, .709, 9):
            part("Scuffed", "MatRibs").box((x, y, -.5765), (.191, .004, .0012), .00055, 1)
    extinguisher(assembly)
